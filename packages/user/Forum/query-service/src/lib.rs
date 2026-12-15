//! Forum's queries.
//!
//! One GraphQL schema, served as pql and nothing else: a client compiles
//! its query text against the schema published at `/pql-schema` and posts
//! the compiled query to `/pql`; the answer is pssz (`psio::graphql`).
//! No query text is parsed here and no JSON is written: there is no
//! `/graphql`. Every list that can grow is a Relay
//! connection read a page at a time in the order of its key ([`pages`]);
//! the few lists that are bounded by design (a community's categories,
//! its pinned topics, a topic's posters) are plain lists.
//!
//! Every query is a key lookup or one page of a range. A members-only
//! community's topics, posts, likes, members and staff log are returned
//! only when the request's signed-in account is a member; anybody is
//! told its name, icon, description and counts, so that it can be found.

pub mod pages;
mod types;

#[psibase::service(name = "forum+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::pages::list;
    use crate::types::*;
    use forum::Db;
    use forum_core::keys::{self, rest, table};
    use forum_core::rows::{self, policy, post_flag, role, standing, topic_flag};
    use forum_core::store::{get, has, page, Slice};
    use psibase::services::http_server;
    use psibase::*;
    use psio::graphql::Connection;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;
    type Page<N> = Answer<Connection<N>>;

    const MEMBERS_ONLY: &str =
        "permission denied: this community shows its content to members only";
    const STAFF_ONLY: &str = "permission denied: staff only";

    fn name(account: u64) -> String {
        AccountNumber::new(account).to_string()
    }

    struct Query {
        user: Option<AccountNumber>,
        db: Db,
        /// Member number to account, as read while answering this request.
        names: Mutex<BTreeMap<(u32, u32), String>>,
    }

    impl Query {
        fn check_user(&self, user: AccountNumber) -> Answer<()> {
            if self.user != Some(user) {
                return Err(format!(
                    "permission denied: this is answered to '{user}' only, signed in to forum"
                ));
            }
            Ok(())
        }

        /// The asker's row in a community, if it is a member there.
        fn viewer(&self, community: u32) -> Option<rows::Member> {
            let row: rows::Member = get(&self.db, &keys::member(self.user?.value, community))?;
            (row.standing == standing::OK || row.standing == standing::SILENCED).then_some(row)
        }

        fn about(&self, community: u32) -> Answer<rows::Community> {
            get(&self.db, &keys::community(community))
                .ok_or_else(|| "no such community".to_string())
        }

        /// The community, if the asker may read its content.
        fn readable(&self, community: u32) -> Answer<(rows::Community, Option<rows::Member>)> {
            let about = self.about(community)?;
            let viewer = self.viewer(community);
            if about.flags & policy::MEMBERS_ONLY != 0 && viewer.is_none() {
                return Err(MEMBERS_ONLY.to_string());
            }
            Ok((about, viewer))
        }

        fn staff_only(&self, community: u32) -> Answer<()> {
            match self.viewer(community) {
                Some(row) if row.role == role::MODERATOR || row.role == role::ADMIN => Ok(()),
                _ => Err(STAFF_ONLY.to_string()),
            }
        }

        fn member_ref(&self, community: u32, no: u32) -> MemberRef {
            if no == 0 {
                return MemberRef::default();
            }
            let account = self
                .names
                .lock()
                .unwrap()
                .entry((community, no))
                .or_insert_with(|| {
                    get::<rows::MemberDir>(&self.db, &keys::member_dir(community, no))
                        .map(|dir| name(dir.account))
                        .unwrap_or_default()
                })
                .clone();
            MemberRef { no, account }
        }

        fn community_of(&self, id: u32, about: rows::Community) -> Option<Community> {
            let meta: rows::Meta = get(&self.db, &keys::meta(id))?;
            let stats: rows::Stats = get(&self.db, &keys::stats(id))?;
            Some(Community {
                id,
                slug: about.slug,
                name: meta.name,
                glyph: meta.glyph,
                hue: meta.hue,
                description: meta.description,
                created: meta.created,
                owner: name(about.owner),
                members_only: about.flags & policy::MEMBERS_ONLY != 0,
                invite_only: about.flags & policy::INVITE_ONLY != 0,
                members_invite: about.flags & policy::MEMBERS_INVITE != 0,
                members: stats.members,
                topics: stats.topics,
                posts: stats.posts,
                last_activity: stats.last_activity,
                seq: stats.seq,
            })
        }

        fn topic_of(&self, community: u32, id: u32) -> Option<Topic> {
            let about: rows::Topic = get(&self.db, &keys::topic(community, id))?;
            let counters: rows::TopicStats = get(&self.db, &keys::topic_stats(community, id))?;
            let posters = [counters.p1, counters.p2, counters.p3, counters.p4];
            Some(Topic {
                id,
                category: about.category,
                title: about.title,
                pinned: about.flags & topic_flag::PINNED != 0,
                closed: about.flags & topic_flag::CLOSED != 0,
                unlisted: about.flags & topic_flag::UNLISTED != 0,
                author: self.member_ref(community, about.author),
                created: about.created,
                bumped: counters.bumped,
                replies: counters.replies,
                likes: counters.likes,
                last_poster: self.member_ref(community, counters.last_poster),
                posters: posters
                    .iter()
                    .filter(|no| **no != 0)
                    .map(|no| self.member_ref(community, *no))
                    .collect(),
            })
        }

        fn title_of(&self, community: u32, topic: u32) -> String {
            get::<rows::Topic>(&self.db, &keys::topic(community, topic))
                .map(|topic| topic.title)
                .unwrap_or_default()
        }

        fn member_of(&self, community: u32, no: u32, dir: rows::MemberDir) -> Member {
            let stats: rows::MemberStats =
                get(&self.db, &keys::member_stats(community, no)).unwrap_or_default();
            Member {
                no,
                account: name(dir.account),
                role: dir.role,
                topics: stats.topics,
                posts: stats.posts,
                likes_received: stats.likes_received,
                last_post: stats.last_post,
            }
        }
    }

    // The query root, on psio's engine alone: each method is a field, its
    // parameters the field's arguments, an `Err` the field's error.
    #[psio::graphql_object]
    impl Query {
        /// Communities, largest first, then by id. A cursor is a
        /// community's place in that order when the page was read.
        fn communities(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Community> {
            let prefix = keys::by_size_all();
            Ok(list(
                &self.db,
                &prefix,
                8,
                first,
                last,
                &before,
                &after,
                |key, _| {
                    let (_, id) = rest::<(u32, u32)>(key, &prefix)?;
                    self.community_of(id, get(&self.db, &keys::community(id))?)
                },
            )?)
        }

        /// A community by its address.
        fn community(&self, slug: String) -> Option<Community> {
            let id: u32 = get(&self.db, &keys::by_slug(&slug))?;
            self.community_of(id, get(&self.db, &keys::community(id))?)
        }

        fn communityById(&self, id: u32) -> Option<Community> {
            self.community_of(id, get(&self.db, &keys::community(id))?)
        }

        /// What changes with every change to a community's content: a page
        /// that holds an older `seq` asks again for what it shows.
        fn pulse(&self, community: u32) -> Option<u32> {
            get::<rows::Stats>(&self.db, &keys::stats(community)).map(|stats| stats.seq)
        }

        /// A community's categories: at most 32, by id.
        fn categories(&self, community: u32) -> Answer<Vec<Category>> {
            self.readable(community)?;
            let prefix = keys::of_community(table::CATEGORY, 0, community);
            let rows = page(
                &self.db,
                &prefix,
                &Slice {
                    limit: rows::bound::CATEGORIES as usize,
                    ..Default::default()
                },
            );
            Ok(rows
                .rows
                .iter()
                .filter_map(|(key, value)| {
                    let id = rest::<u8>(key, &prefix)?;
                    let row = psio::from_pssz::<rows::Category>(value).ok()?;
                    let count: rows::CategoryStats =
                        get(&self.db, &keys::category_stats(community, id)).unwrap_or_default();
                    Some(Category {
                        id,
                        name: row.name,
                        description: row.description,
                        hue: row.hue,
                        staff_only: row.flags & rows::category_flag::STAFF_ONLY != 0,
                        topics: count.topics,
                    })
                })
                .collect())
        }

        /// A community's pinned topics: at most 8.
        fn pinned(&self, community: u32) -> Answer<Vec<Topic>> {
            self.readable(community)?;
            let prefix = keys::of_community(table::TOPIC, 1, community);
            let rows = page(
                &self.db,
                &prefix,
                &Slice {
                    limit: rows::bound::PINNED,
                    ..Default::default()
                },
            );
            Ok(rows
                .rows
                .iter()
                .filter_map(|(key, _)| self.topic_of(community, rest::<u32>(key, &prefix)?))
                .collect())
        }

        /// `user`'s communities and the invitations that wait for it, by
        /// community id. The user only.
        fn myCommunities(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Membership> {
            self.check_user(user)?;
            let prefix = keys::members_of(user.value);
            Ok(list(
                &self.db,
                &prefix,
                4,
                first,
                last,
                &before,
                &after,
                |key, value| {
                    let community = rest::<u32>(key, &prefix)?;
                    let row = psio::from_pssz::<rows::Member>(value).ok()?;
                    let about: rows::Community = get(&self.db, &keys::community(community))?;
                    let meta: rows::Meta = get(&self.db, &keys::meta(community))?;
                    Some(Membership {
                        community,
                        owner: about.owner == user.value,
                        slug: about.slug,
                        name: meta.name,
                        glyph: meta.glyph,
                        hue: meta.hue,
                        member_no: row.member_no,
                        role: row.role,
                        standing: row.standing,
                        until: row.until,
                    })
                },
            )?)
        }

        /// `user`'s place in one community; none if it has none. The user only.
        fn membership(&self, community: u32, user: AccountNumber) -> Answer<Option<Membership>> {
            self.check_user(user)?;
            let Some(row) = get::<rows::Member>(&self.db, &keys::member(user.value, community))
            else {
                return Ok(None);
            };
            let about = self.about(community)?;
            let meta: rows::Meta = get(&self.db, &keys::meta(community)).unwrap_or_default();
            Ok(Some(Membership {
                community,
                owner: about.owner == user.value,
                slug: about.slug,
                name: meta.name,
                glyph: meta.glyph,
                hue: meta.hue,
                member_no: row.member_no,
                role: row.role,
                standing: row.standing,
                until: row.until,
            }))
        }

        /// A community's listed topics, most recent activity first; with
        /// `category`, that category's only.
        fn topics(
            &self,
            community: u32,
            category: Option<u8>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Topic> {
            self.readable(community)?;
            let prefix = match category {
                Some(category) => keys::latest_in(community, category),
                None => keys::latest_of(community),
            };
            Ok(list(
                &self.db,
                &prefix,
                8,
                first,
                last,
                &before,
                &after,
                |key, _| {
                    let (_, id) = rest::<(u32, u32)>(key, &prefix)?;
                    self.topic_of(community, id)
                },
            )?)
        }

        fn topic(&self, community: u32, id: u32) -> Answer<Option<Topic>> {
            self.readable(community)?;
            Ok(self.topic_of(community, id))
        }

        /// A topic's posts, in order. A cursor is a post's number.
        fn posts(
            &self,
            community: u32,
            topic: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Post> {
            let (_, viewer) = self.readable(community)?;
            let me = viewer.as_ref().map_or(0, |row| row.member_no);
            let staff = viewer
                .as_ref()
                .is_some_and(|row| row.role == role::MODERATOR || row.role == role::ADMIN);
            let prefix = keys::posts_of(community, topic);
            Ok(list(
                &self.db,
                &prefix,
                2,
                first,
                last,
                &before,
                &after,
                |key, value| {
                    let number = rest::<u16>(key, &prefix)?;
                    let row = psio::from_pssz::<rows::Post>(value).ok()?;
                    let counters: rows::PostStats =
                        get(&self.db, &keys::post_stats(community, topic, number))
                            .unwrap_or_default();
                    let hidden = row.flags & post_flag::HIDDEN != 0;
                    let shown = !hidden || staff || row.author == me;
                    Some(Post {
                        number,
                        author: self.member_ref(community, row.author),
                        time: row.time,
                        reply_to: row.reply_to,
                        edited: row.edited,
                        deleted: row.flags & post_flag::DELETED != 0,
                        hidden,
                        brotli: row.flags & post_flag::BROTLI != 0,
                        text_len: row.text_len,
                        body: if shown {
                            psio::hex::to_hex_lower(&row.body)
                        } else {
                            String::new()
                        },
                        mentions: row
                            .mentions
                            .iter()
                            .map(|no| self.member_ref(community, *no))
                            .collect(),
                        likes: counters.likes,
                        liked: me != 0 && has(&self.db, &keys::like(community, topic, number, me)),
                    })
                },
            )?)
        }

        /// Who liked a post, by member number.
        fn likes(
            &self,
            community: u32,
            topic: u32,
            post: u16,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<MemberRef> {
            self.readable(community)?;
            let prefix = keys::likes_of(community, topic, post);
            Ok(list(
                &self.db,
                &prefix,
                4,
                first,
                last,
                &before,
                &after,
                |key, _| Some(self.member_ref(community, rest::<u32>(key, &prefix)?)),
            )?)
        }

        /// A community's members, in the order they joined.
        fn members(
            &self,
            community: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Member> {
            self.readable(community)?;
            let prefix = keys::of_community(table::MEMBER_DIR, 0, community);
            Ok(list(
                &self.db,
                &prefix,
                4,
                first,
                last,
                &before,
                &after,
                |key, value| {
                    let dir = psio::from_pssz::<rows::MemberDir>(value).ok()?;
                    Some(self.member_of(community, rest::<u32>(key, &prefix)?, dir))
                },
            )?)
        }

        /// A community's admins and moderators. Told to anybody: who runs
        /// a community is part of what it says of itself.
        fn staff(
            &self,
            community: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Member> {
            let prefix = keys::of_community(table::MEMBER_DIR, 1, community);
            Ok(list(
                &self.db,
                &prefix,
                4,
                first,
                last,
                &before,
                &after,
                |key, _| {
                    let no = rest::<u32>(key, &prefix)?;
                    Some(self.member_of(
                        community,
                        no,
                        get(&self.db, &keys::member_dir(community, no))?,
                    ))
                },
            )?)
        }

        /// One member, by account.
        fn member(&self, community: u32, account: AccountNumber) -> Answer<Option<Member>> {
            self.readable(community)?;
            let Some(row) = get::<rows::Member>(&self.db, &keys::member(account.value, community))
            else {
                return Ok(None);
            };
            if row.standing == standing::INVITED || row.member_no == 0 {
                return Ok(None);
            }
            Ok(get(&self.db, &keys::member_dir(community, row.member_no))
                .map(|dir| self.member_of(community, row.member_no, dir)))
        }

        /// A member's posts, newest first.
        fn memberPosts(
            &self,
            community: u32,
            member: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<PostRef> {
            self.readable(community)?;
            let prefix = keys::posts_by(community, member);
            Ok(list(
                &self.db,
                &prefix,
                10,
                first,
                last,
                &before,
                &after,
                |key, _| {
                    let (time, topic, post) = rest::<(u32, u32, u16)>(key, &prefix)?;
                    Some(PostRef {
                        topic,
                        post,
                        time: !time,
                        title: self.title_of(community, topic),
                    })
                },
            )?)
        }

        /// `user`'s notifications in a community, oldest first: ask for
        /// the `last` ones. At most 32 are kept. The user only.
        fn notifications(
            &self,
            community: u32,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Notification> {
            self.check_user(user)?;
            let Some(me) = self.viewer(community) else {
                return Err(MEMBERS_ONLY.to_string());
            };
            let prefix = keys::notifs_of(community, me.member_no);
            Ok(list(
                &self.db,
                &prefix,
                4,
                first,
                last,
                &before,
                &after,
                |key, value| {
                    let row = psio::from_pssz::<rows::Notif>(value).ok()?;
                    Some(Notification {
                        seq: rest::<u32>(key, &prefix)?,
                        kind: row.kind,
                        actor: self.member_ref(community, row.actor),
                        topic: row.topic,
                        post: row.post,
                        time: row.time,
                        title: self.title_of(community, row.topic),
                    })
                },
            )?)
        }

        /// The open flags, by topic and post. Staff only.
        fn reviewQueue(
            &self,
            community: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Flag> {
            self.staff_only(community)?;
            let prefix = keys::of_community(table::FLAG, 0, community);
            Ok(list(
                &self.db,
                &prefix,
                10,
                first,
                last,
                &before,
                &after,
                |key, value| {
                    let (topic, post, reporter) = rest::<(u32, u16, u32)>(key, &prefix)?;
                    let row = psio::from_pssz::<rows::Flag>(value).ok()?;
                    Some(Flag {
                        topic,
                        post,
                        reporter: self.member_ref(community, reporter),
                        reason: row.reason,
                        time: row.time,
                        title: self.title_of(community, topic),
                    })
                },
            )?)
        }

        /// The staff's actions, oldest first: ask for the `last` ones. Staff only.
        fn staffLog(
            &self,
            community: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<LogEntry> {
            self.staff_only(community)?;
            let prefix = keys::of_community(table::MOD_LOG, 0, community);
            Ok(list(
                &self.db,
                &prefix,
                4,
                first,
                last,
                &before,
                &after,
                |key, value| {
                    let row = psio::from_pssz::<rows::ModLog>(value).ok()?;
                    Some(LogEntry {
                        seq: rest::<u32>(key, &prefix)?,
                        kind: row.kind,
                        actor: self.member_ref(community, row.actor),
                        target: self.member_ref(community, row.target),
                        topic: row.topic,
                        post: row.post,
                        time: row.time,
                    })
                },
            )?)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );

        // A session of another host, or a request another app's page made
        // through the node, is told what anybody is told.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app
            && request.host.eq_ignore_ascii_case(&format!("forum.{root}")))
        .then_some(user)
        .flatten();

        // Who is asking is decided once, above. `POST /pql` and
        // `GET /pql-schema` are the queries; anything else is a file of
        // the site, which is kept in Files (the folder `site`).
        let root = Query {
            user,
            db: Db::open(KvMode::Read),
            names: Mutex::new(BTreeMap::new()),
        };
        serve_pql(&request, &root).or_else(|| psibase::serve_site(&request, "site"))
    }
}
