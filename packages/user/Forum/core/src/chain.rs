//! The chain thread: who may act. It reads the community's row and one
//! 10-byte row for each account it must check, keeps communities and
//! memberships, and hands everything else to the index with the sender's
//! member number and role stamped on it. Posting, replying, editing and
//! liking write nothing here.

use crate::events::{Changed, Event, Membership, Noticed, Settings};
use crate::index::{self, Outcome, Request, Who};
use crate::keys;
use crate::rows::*;
use crate::store::{get, put, Store};
use crate::Refused;

/// One action: the database, who sent it, when, and the events it emits.
pub struct Act<'a, S: Store> {
    pub store: &'a mut S,
    pub sender: Account,
    pub now: u32,
    pub events: Vec<Event>,
}

fn valid_slug(slug: &str) -> bool {
    (bound::SLUG_MIN..=bound::SLUG).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
}

impl<'a, S: Store> Act<'a, S> {
    pub fn new(store: &'a mut S, sender: Account, now: u32) -> Self {
        Act {
            store,
            sender,
            now,
            events: Vec::new(),
        }
    }

    fn community(&self, id: u32) -> Result<Community, Refused> {
        get(self.store, &keys::community(id)).ok_or("no such community")
    }

    fn row(&self, account: Account, community: u32) -> Option<Member> {
        get(self.store, &keys::member(account, community))
    }

    /// The row of an account that is a member (silenced or not).
    fn member(&self, account: Account, community: u32) -> Option<Member> {
        self.row(account, community)
            .filter(|row| row.standing == standing::OK || row.standing == standing::SILENCED)
    }

    /// The sender, as a member who may act now.
    fn acting(&self, community: u32) -> Result<(Community, Member), Refused> {
        let about = self.community(community)?;
        let row = self
            .member(self.sender, community)
            .ok_or("not a member of this community")?;
        if row.standing == standing::SILENCED && row.until > self.now {
            return Err("you are silenced in this community");
        }
        Ok((about, row))
    }

    fn staff(&self, community: u32) -> Result<(Community, Member), Refused> {
        let (about, row) = self.acting(community)?;
        if row.role != role::MODERATOR && row.role != role::ADMIN {
            return Err("staff only");
        }
        Ok((about, row))
    }

    fn admin(&self, community: u32) -> Result<(Community, Member), Refused> {
        let (about, row) = self.acting(community)?;
        if row.role != role::ADMIN {
            return Err("admins only");
        }
        Ok((about, row))
    }

    fn may_invite(&self, community: u32) -> Result<(Community, Member), Refused> {
        let (about, row) = self.acting(community)?;
        if row.role == role::MEMBER && about.flags & policy::MEMBERS_INVITE == 0 {
            return Err("only staff invite to this community");
        }
        Ok((about, row))
    }

    fn index(
        &mut self,
        community: u32,
        who: &Member,
        request: Request,
    ) -> Result<Outcome, Refused> {
        let who = Who {
            member: who.member_no,
            role: who.role,
        };
        let outcome = index::apply(self.store, community, who, self.now, request)?;
        if !outcome.noticed.is_empty() {
            self.events.push(Event::Noticed(
                outcome.noticed.clone(),
                Noticed { community },
            ));
        }
        Ok(outcome)
    }

    /// A request about content: applied, and open pages told what to fetch.
    fn content(
        &mut self,
        community: u32,
        who: &Member,
        request: Request,
    ) -> Result<Outcome, Refused> {
        let outcome = self.index(community, who, request)?;
        self.events.push(Event::Changed(Changed {
            community,
            topic: outcome.topic,
        }));
        Ok(outcome)
    }

    fn tell(&mut self, account: Account, community: u32, row: Option<&Member>) {
        let said = match row {
            Some(row) => Membership {
                community,
                present: true,
                member_no: row.member_no,
                role: row.role,
                standing: row.standing,
                until: row.until,
            },
            None => Membership {
                community,
                ..Default::default()
            },
        };
        self.events.push(Event::Membership(account, said));
    }

    // ------------------------------------------------------ communities

    pub fn create_community(
        &mut self,
        slug: String,
        flags: u8,
        hue: u16,
        glyph: String,
        name: String,
        description: String,
    ) -> Result<u32, Refused> {
        if !valid_slug(&slug) {
            return Err("an address is 3 to 24 of a-z, 0-9 and hyphen");
        }
        if crate::store::has(self.store, &keys::by_slug(&slug)) {
            return Err("that address is taken");
        }
        let mut config: Config =
            get(self.store, &keys::config()).unwrap_or(Config { next_community: 1 });
        let id = config.next_community;
        config.next_community += 1;
        let me = Member {
            member_no: 1,
            role: role::ADMIN,
            standing: standing::OK,
            until: 0,
        };
        // The index first: it refuses a bad name before anything is kept.
        self.index(
            id,
            &me,
            Request::Created {
                account: self.sender,
                hue,
                glyph,
                name,
                description,
            },
        )?;
        put(self.store, &keys::config(), &config);
        let about = Community {
            owner: self.sender,
            flags: flags & policy::ALL,
            index_thread: 2 + (id % 2) as u8,
            next_member: 2,
            slug: slug.clone(),
        };
        put(self.store, &keys::community(id), &about);
        put(self.store, &keys::by_slug(&slug), &id);
        put(self.store, &keys::member(self.sender, id), &me);
        self.tell(self.sender, id, Some(&me));
        self.events.push(Event::Settings(Settings {
            community: id,
            flags: about.flags,
        }));
        Ok(id)
    }

    pub fn set_policy(&mut self, community: u32, flags: u8) -> Result<(), Refused> {
        let (mut about, _) = self.admin(community)?;
        about.flags = flags & policy::ALL;
        put(self.store, &keys::community(community), &about);
        self.events.push(Event::Settings(Settings {
            community,
            flags: about.flags,
        }));
        Ok(())
    }

    pub fn set_meta(
        &mut self,
        community: u32,
        hue: u16,
        glyph: String,
        name: String,
        description: String,
    ) -> Result<(), Refused> {
        let (about, me) = self.admin(community)?;
        self.index(
            community,
            &me,
            Request::MetaSet {
                hue,
                glyph,
                name,
                description,
            },
        )?;
        self.events.push(Event::Settings(Settings {
            community,
            flags: about.flags,
        }));
        Ok(())
    }

    pub fn set_category(
        &mut self,
        community: u32,
        category: u8,
        hue: u16,
        flags: u8,
        name: String,
        description: String,
    ) -> Result<(), Refused> {
        let (about, me) = self.admin(community)?;
        self.index(
            community,
            &me,
            Request::CategorySet {
                category,
                hue,
                flags,
                name,
                description,
            },
        )?;
        self.events.push(Event::Settings(Settings {
            community,
            flags: about.flags,
        }));
        Ok(())
    }

    pub fn remove_category(&mut self, community: u32, category: u8) -> Result<(), Refused> {
        let (about, me) = self.admin(community)?;
        self.index(community, &me, Request::CategoryRemoved { category })?;
        self.events.push(Event::Settings(Settings {
            community,
            flags: about.flags,
        }));
        Ok(())
    }

    // ------------------------------------------------------- membership

    /// Makes `account` a member with the next number.
    fn admit(
        &mut self,
        community: u32,
        mut about: Community,
        account: Account,
    ) -> Result<(), Refused> {
        let row = Member {
            member_no: about.next_member,
            role: role::MEMBER,
            standing: standing::OK,
            until: 0,
        };
        about.next_member += 1;
        put(self.store, &keys::community(community), &about);
        put(self.store, &keys::member(account, community), &row);
        self.index(
            community,
            &row,
            Request::Joined {
                member: row.member_no,
                account,
            },
        )?;
        self.tell(account, community, Some(&row));
        self.events.push(Event::Changed(Changed {
            community,
            topic: 0,
        }));
        Ok(())
    }

    /// Why the sender cannot become a member, if it cannot.
    fn may_enter(&self, community: u32) -> Result<Option<Member>, Refused> {
        let row = self.row(self.sender, community);
        match row.as_ref().map(|row| row.standing) {
            Some(standing::BANNED) => Err("you are banned from this community"),
            Some(standing::OK) | Some(standing::SILENCED) => Err("already a member"),
            _ => Ok(row),
        }
    }

    pub fn join(&mut self, community: u32) -> Result<(), Refused> {
        let about = self.community(community)?;
        let invited = self
            .may_enter(community)?
            .is_some_and(|row| row.until > self.now);
        if about.flags & policy::INVITE_ONLY != 0 && !invited {
            return Err("this community is invite only");
        }
        self.admit(community, about, self.sender)
    }

    pub fn accept_invite(&mut self, community: u32) -> Result<(), Refused> {
        let about = self.community(community)?;
        match self.may_enter(community)? {
            Some(row) if row.until > self.now => self.admit(community, about, self.sender),
            _ => Err("no invitation waits for you here"),
        }
    }

    pub fn decline_invite(&mut self, community: u32) -> Result<(), Refused> {
        match self.row(self.sender, community) {
            Some(row) if row.standing == standing::INVITED => {
                self.store.remove(&keys::member(self.sender, community));
                self.tell(self.sender, community, None);
                Ok(())
            }
            _ => Err("no invitation waits for you here"),
        }
    }

    pub fn leave(&mut self, community: u32) -> Result<(), Refused> {
        let (about, me) = self.acting(community)?;
        if about.owner == self.sender {
            return Err("the owner hands the community on before leaving");
        }
        self.store.remove(&keys::member(self.sender, community));
        self.index(
            community,
            &me,
            Request::Left {
                member: me.member_no,
            },
        )?;
        self.tell(self.sender, community, None);
        self.events.push(Event::Changed(Changed {
            community,
            topic: 0,
        }));
        Ok(())
    }

    pub fn invite(&mut self, community: u32, account: Account) -> Result<(), Refused> {
        let (_, me) = self.may_invite(community)?;
        match self.row(account, community) {
            Some(row) if row.standing == standing::INVITED && row.until <= self.now => {}
            Some(row) if row.standing == standing::INVITED => return Err("already invited"),
            Some(row) if row.standing == standing::BANNED => {
                return Err("that account is banned here")
            }
            Some(_) => return Err("already a member"),
            None => {}
        }
        let row = Member {
            member_no: me.member_no,
            role: role::MEMBER,
            standing: standing::INVITED,
            until: self.now + bound::INVITE_SECONDS,
        };
        put(self.store, &keys::member(account, community), &row);
        self.tell(account, community, Some(&row));
        Ok(())
    }

    pub fn create_invite_link(
        &mut self,
        community: u32,
        secret_hash: u128,
        uses: u16,
        expires: u32,
    ) -> Result<(), Refused> {
        let (_, me) = self.may_invite(community)?;
        if uses == 0 || expires <= self.now {
            return Err("a link has uses and an end in the future");
        }
        put(
            self.store,
            &keys::invite_link(community, secret_hash),
            &InviteLink {
                inviter: me.member_no,
                uses_left: uses,
                expires,
            },
        );
        Ok(())
    }

    pub fn join_with_link(&mut self, community: u32, secret_hash: u128) -> Result<(), Refused> {
        let about = self.community(community)?;
        self.may_enter(community)?;
        let key = keys::invite_link(community, secret_hash);
        let mut link: InviteLink = get(self.store, &key).ok_or("that link is not valid")?;
        if link.expires <= self.now || link.uses_left == 0 {
            return Err("that link is not valid");
        }
        link.uses_left -= 1;
        if link.uses_left == 0 {
            self.store.remove(&key);
        } else {
            put(self.store, &key, &link);
        }
        self.admit(community, about, self.sender)
    }

    pub fn revoke_invite_link(&mut self, community: u32, secret_hash: u128) -> Result<(), Refused> {
        let (_, me) = self.acting(community)?;
        let key = keys::invite_link(community, secret_hash);
        let link: InviteLink = get(self.store, &key).ok_or("no such link")?;
        if link.inviter != me.member_no && me.role == role::MEMBER {
            return Err("only its maker or staff revoke a link");
        }
        self.store.remove(&key);
        Ok(())
    }

    // ------------------------------------------------- roles and standing

    pub fn set_role(&mut self, community: u32, account: Account, new: u8) -> Result<(), Refused> {
        let (about, me) = self.admin(community)?;
        if new > role::ADMIN {
            return Err("no such role");
        }
        if account == about.owner {
            return Err("the owner's role does not change");
        }
        let mut row = self
            .member(account, community)
            .ok_or("not a member of this community")?;
        row.role = new;
        put(self.store, &keys::member(account, community), &row);
        self.index(
            community,
            &me,
            Request::RoleSet {
                member: row.member_no,
                role: new,
                kind: modlog::ROLE,
            },
        )?;
        self.tell(account, community, Some(&row));
        self.events.push(Event::Changed(Changed {
            community,
            topic: 0,
        }));
        Ok(())
    }

    pub fn transfer_ownership(&mut self, community: u32, to: Account) -> Result<(), Refused> {
        let (mut about, me) = self.acting(community)?;
        if about.owner != self.sender {
            return Err("only the owner hands the community on");
        }
        let mut row = self
            .member(to, community)
            .ok_or("not a member of this community")?;
        row.role = role::ADMIN;
        about.owner = to;
        put(self.store, &keys::community(community), &about);
        put(self.store, &keys::member(to, community), &row);
        self.index(
            community,
            &me,
            Request::RoleSet {
                member: row.member_no,
                role: role::ADMIN,
                kind: modlog::OWNER,
            },
        )?;
        self.tell(to, community, Some(&row));
        self.events.push(Event::Settings(Settings {
            community,
            flags: about.flags,
        }));
        Ok(())
    }

    /// The sender as staff, and `account`'s row if the sender may act on it:
    /// not on the owner, not on staff of equal or higher role.
    fn over(&self, community: u32, account: Account) -> Result<(Member, Option<Member>), Refused> {
        let (about, me) = self.staff(community)?;
        let row = self.row(account, community);
        let outranked = row.as_ref().is_some_and(|row| {
            row.standing != standing::INVITED
                && row.standing != standing::BANNED
                && row.role >= me.role
        });
        if account == about.owner || account == self.sender || outranked {
            return Err("not on staff of equal or higher role");
        }
        Ok((me, row))
    }

    /// `until` 0 ends a silence.
    pub fn silence(&mut self, community: u32, account: Account, until: u32) -> Result<(), Refused> {
        let (me, row) = self.over(community, account)?;
        let mut row = row
            .filter(|row| row.standing == standing::OK || row.standing == standing::SILENCED)
            .ok_or("not a member of this community")?;
        let on = until > self.now;
        row.standing = if on { standing::SILENCED } else { standing::OK };
        row.until = if on { until } else { 0 };
        put(self.store, &keys::member(account, community), &row);
        let kind = if on {
            modlog::SILENCED
        } else {
            modlog::UNSILENCED
        };
        self.index(
            community,
            &me,
            Request::Moderated {
                kind,
                target: row.member_no,
            },
        )?;
        self.tell(account, community, Some(&row));
        Ok(())
    }

    pub fn ban(&mut self, community: u32, account: Account) -> Result<(), Refused> {
        let (me, row) = self.over(community, account)?;
        let was =
            row.filter(|row| row.standing == standing::OK || row.standing == standing::SILENCED);
        // The row stays, so that the ban holds. The member number is kept:
        // the account's posts are still its own.
        let banned = Member {
            member_no: was.as_ref().map_or(0, |row| row.member_no),
            role: role::MEMBER,
            standing: standing::BANNED,
            until: 0,
        };
        put(self.store, &keys::member(account, community), &banned);
        if let Some(was) = was {
            self.index(
                community,
                &me,
                Request::Left {
                    member: was.member_no,
                },
            )?;
        }
        self.index(
            community,
            &me,
            Request::Moderated {
                kind: modlog::BANNED,
                target: banned.member_no,
            },
        )?;
        self.tell(account, community, Some(&banned));
        self.events.push(Event::Changed(Changed {
            community,
            topic: 0,
        }));
        Ok(())
    }

    pub fn unban(&mut self, community: u32, account: Account) -> Result<(), Refused> {
        let (_, me) = self.staff(community)?;
        match self.row(account, community) {
            Some(row) if row.standing == standing::BANNED => {
                self.store.remove(&keys::member(account, community));
                self.index(
                    community,
                    &me,
                    Request::Moderated {
                        kind: modlog::UNBANNED,
                        target: row.member_no,
                    },
                )?;
                self.tell(account, community, None);
                Ok(())
            }
            _ => Err("that account is not banned here"),
        }
    }

    // ---------------------------------------------------------- content
    // Two reads, no write: everything is the index's.

    pub fn new_topic(
        &mut self,
        community: u32,
        category: u8,
        title: String,
        body: Body,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        self.content(
            community,
            &me,
            Request::NewTopic {
                category,
                title,
                body,
            },
        )
    }

    /// A mention of an account that is not a member is dropped.
    pub fn reply(
        &mut self,
        community: u32,
        topic: u32,
        reply_to: u16,
        mentions: &[Account],
        body: Body,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        if mentions.len() > bound::MENTIONS {
            return Err("at most 8 mentions");
        }
        let mut numbers = Vec::with_capacity(mentions.len());
        for account in mentions {
            if let Some(row) = self.member(*account, community) {
                if !numbers.contains(&row.member_no) {
                    numbers.push(row.member_no);
                }
            }
        }
        self.content(
            community,
            &me,
            Request::Reply {
                topic,
                reply_to,
                mentions: numbers,
                body,
            },
        )
    }

    pub fn edit_post(
        &mut self,
        community: u32,
        topic: u32,
        post: u16,
        body: Body,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        self.content(community, &me, Request::EditPost { topic, post, body })
    }

    pub fn edit_topic(
        &mut self,
        community: u32,
        topic: u32,
        title: String,
        category: u8,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        self.content(
            community,
            &me,
            Request::EditTopic {
                topic,
                title,
                category,
            },
        )
    }

    pub fn delete_post(
        &mut self,
        community: u32,
        topic: u32,
        post: u16,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        self.content(community, &me, Request::DeletePost { topic, post })
    }

    pub fn like(
        &mut self,
        community: u32,
        topic: u32,
        post: u16,
        on: bool,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        self.content(community, &me, Request::Like { topic, post, on })
    }

    pub fn flag(
        &mut self,
        community: u32,
        topic: u32,
        post: u16,
        reason: u8,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.acting(community)?;
        self.index(
            community,
            &me,
            Request::Flag {
                topic,
                post,
                reason,
            },
        )
    }

    pub fn set_topic_flags(
        &mut self,
        community: u32,
        topic: u32,
        flags: u8,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.staff(community)?;
        self.content(community, &me, Request::SetTopicFlags { topic, flags })
    }

    pub fn hide_post(
        &mut self,
        community: u32,
        topic: u32,
        post: u16,
        hidden: bool,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.staff(community)?;
        self.content(
            community,
            &me,
            Request::HidePost {
                topic,
                post,
                hidden,
            },
        )
    }

    pub fn resolve_flags(
        &mut self,
        community: u32,
        topic: u32,
        post: u16,
    ) -> Result<Outcome, Refused> {
        let (_, me) = self.staff(community)?;
        self.index(community, &me, Request::ResolveFlags { topic, post })
    }
}
