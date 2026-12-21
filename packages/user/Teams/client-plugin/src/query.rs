//! The plugin's live schema (`teams_client_api::live`), answered from what
//! the plugin holds and from nothing else: a resolver never waits and asks
//! nobody. What a field needs that is not held is NOTED ([`Lack`]); whoever
//! runs the query (`crate::live`) has it read, once, and runs the query
//! again. A read that failed is the field's failure, with why.
//!
//! Every field answers what the call of its name answers, by the same
//! definitions (`crate::team_held` and those beside it): a call reads
//! first and answers by them; a field is answered by them once what it
//! needs is held.

use crate::api::live::{LAST_RANGE, NOT_SIGNED_IN, TOO_MUCH};
use crate::api::{Found, History, Line, Session, Team, TeamRef, Thread, Unread, MAX_LINES};
use crate::{fold, Joined, Own, NOT_A_TEAMMATE, NOT_IN_TEAM, STATE};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// What a field needs that the plugin does not hold.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lack {
    /// The person's own record: their teams, and what they saved.
    Own,
    /// Every member's file of a team.
    Team(String),
    /// The two files of a direct conversation: the team, and the teammate
    /// (the account as files are kept under it).
    Direct(String, String),
    /// What every teammate wrote to the person alone, and the person to
    /// them, in a team.
    Directs(String),
    /// How far a conversation was read on this device: the team, the
    /// conversation.
    Marks(String, String),
}

/// A field of the root as a query asks for it: its name and its arguments.
/// (`session` is not one: it is answered whatever else is.)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asked {
    Teams,
    Team(String),
    Lines(String, String, Option<i32>),
    Thread(String, String, String),
    Threads(String),
    Saved(String),
    Unread(String),
    History(String, String),
}

/// What a query is answered from: what is held for the account `user`.
pub struct Root {
    /// The account that is signed in; empty: nobody.
    user: String,
    /// What the fields needed and the plugin does not hold.
    pub lacks: RefCell<BTreeSet<Lack>>,
    /// The fields that are not answered: with them the answer is more than
    /// one item carries ([`TOO_MUCH`]).
    refused: BTreeSet<Asked>,
    /// Some: every field but this one is not answered (how much of an
    /// answer is one field's).
    only: Option<Asked>,
    /// The fields that were asked for and are answered.
    pub asked: RefCell<BTreeSet<Asked>>,
}

impl Root {
    /// The root for the account `user`, without the fields `refused`.
    pub fn new(user: &str, refused: BTreeSet<Asked>) -> Root {
        Root {
            user: user.to_string(),
            lacks: RefCell::new(BTreeSet::new()),
            refused,
            only: None,
            asked: RefCell::new(BTreeSet::new()),
        }
    }

    /// The root that answers the field `one` and no other.
    pub fn only(user: &str, one: Asked) -> Root {
        Root {
            only: Some(one),
            ..Root::new(user, BTreeSet::new())
        }
    }

    /// A field is asked for: whether it is answered at all.
    fn ask(&self, what: Asked) -> Result<(), String> {
        if self.user.is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        let refused = match &self.only {
            Some(one) => *one != what,
            None => self.refused.contains(&what),
        };
        if refused {
            return Err(TOO_MUCH.to_string());
        }
        self.asked.borrow_mut().insert(what);
        Ok(())
    }

    /// The field needs what is not held. Where its read failed, that is the
    /// field's failure. Else it is noted, and what the field answers now
    /// goes to nobody: the query is run again once it was read.
    fn lacks<T>(&self, lack: Lack) -> Result<T, String> {
        match crate::failure_of(&lack) {
            Some(why) => Err(why),
            None => {
                self.lacks.borrow_mut().insert(lack);
                Err(String::new())
            }
        }
    }

    /// The person's own record.
    fn own(&self) -> Result<Own, String> {
        match STATE.with(|s| s.borrow().own.clone()) {
            Some(own) => Ok(own),
            None => self.lacks(Lack::Own),
        }
    }

    /// A team the person is in, with every member's file of it held.
    fn team_of(&self, own: &Own, team: &str) -> Result<Joined, String> {
        let joined = own
            .teams
            .iter()
            .find(|t| t.id == team)
            .ok_or_else(|| NOT_IN_TEAM.to_string())?;
        self.read(joined)?;
        Ok(joined.clone())
    }

    /// Every member's file of the team is held.
    fn read(&self, joined: &Joined) -> Result<(), String> {
        match crate::with_held(&joined.id, |held| held.read) {
            true => Ok(()),
            false => self.lacks(Lack::Team(joined.id.clone())),
        }
    }

    /// The conversation a field names, with everything it shows held: the
    /// conversation AS IT IS HELD (a channel's id, or `@` and the
    /// teammate's account as files are kept under it), and what the person
    /// saved.
    ///
    /// WHICH TEAMMATE `@account` IS, BY THE ACCOUNT'S NUMBER: the name and
    /// the text of its number are one conversation, and a text that is no
    /// member's is nobody's.
    fn conversation(
        &self,
        team: &str,
        conversation: &str,
    ) -> Result<(String, BTreeSet<String>), String> {
        let own = self.own()?;
        let joined = self.team_of(&own, team)?;
        let saved = crate::saved_ids(&own);
        let Some(text) = conversation.strip_prefix('@') else {
            return Ok((conversation.to_string(), saved));
        };
        let peer = fold::number(text)
            .and_then(|number| {
                crate::members_of(&joined).into_iter().find(|member| {
                    crate::is_account(member) && fold::number(member) == Some(number)
                })
            })
            .ok_or_else(|| NOT_A_TEAMMATE.to_string())?;
        let held = crate::with_held(team, |held| {
            held.direct.contains_key(&(peer.clone(), self.user.clone()))
        });
        if !held {
            return self.lacks(Lack::Direct(team.to_string(), peer));
        }
        Ok((format!("@{peer}"), saved))
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// Who is signed in, with the name that is held of them (Profiles is
    /// not asked). null: nobody is. Every other field fails with
    /// `not-signed-in` then.
    fn session(&self) -> Option<Session> {
        (!self.user.is_empty()).then(|| crate::session_held(&self.user))
    }

    /// The teams the person is in, from their own record, in the order
    /// they joined them. It fails with `vault-locked` where the vault
    /// cannot open the record now, else with why it could not be read.
    fn teams(&self) -> Result<Vec<TeamRef>, String> {
        self.ask(Asked::Teams)?;
        Ok(self
            .own()?
            .teams
            .into_iter()
            .map(|t| TeamRef {
                id: t.id,
                name: t.name,
            })
            .collect())
    }

    /// One team (`team`: its id) as its members' files say it. null: the
    /// person is not in it. It fails as `teams` does.
    fn team(&self, team: String) -> Result<Option<Team>, String> {
        self.ask(Asked::Team(team.clone()))?;
        let own = self.own()?;
        let Some(joined) = own.teams.iter().find(|t| t.id == team) else {
            return Ok(None);
        };
        self.read(joined)?;
        Ok(Some(crate::team_held(&self.user, joined)))
    }

    /// The newest lines a conversation itself shows, the oldest first:
    /// every message that is no answer in a thread, the answers also sent
    /// to the conversation, and the changes of how long it keeps its
    /// messages. `conversation`: a channel's id, or `@account` for the
    /// one with a teammate. `last`: how many, 1 to 500; not given: 500. A
    /// value outside that fails the field: nothing is cut down silently.
    /// It fails with "you are not in that team", with "that is not a
    /// teammate", and as `teams` does.
    fn lines(
        &self,
        team: String,
        conversation: String,
        last: Option<i32>,
    ) -> Result<Vec<Line>, String> {
        self.ask(Asked::Lines(team.clone(), conversation.clone(), last))?;
        let most = match last {
            None => MAX_LINES,
            Some(last) if (1..=MAX_LINES as i32).contains(&last) => last as usize,
            Some(_) => return Err(LAST_RANGE.to_string()),
        };
        let (conversation, saved) = self.conversation(&team, &conversation)?;
        let mut lines = fold::shown(crate::folded_held(&self.user, &team, &conversation, &saved));
        if lines.len() > most {
            lines.drain(..lines.len() - most);
        }
        Ok(lines)
    }

    /// One thread of a conversation: the line `root` (its id) and every
    /// answer to it, the oldest first. null: no such line is there. It
    /// fails as `lines` does.
    fn thread(
        &self,
        team: String,
        conversation: String,
        root: String,
    ) -> Result<Option<Thread>, String> {
        self.ask(Asked::Thread(
            team.clone(),
            conversation.clone(),
            root.clone(),
        ))?;
        let (conversation, saved) = self.conversation(&team, &conversation)?;
        Ok(fold::thread(
            &crate::folded_held(&self.user, &team, &conversation, &saved),
            &root,
        ))
    }

    /// The threads of the team's channels that the person wrote in or is
    /// mentioned in: each with its first line, and its last answer. It
    /// fails with "you are not in that team", and as `teams` does.
    fn threads(&self, team: String) -> Result<Vec<Found>, String> {
        self.ask(Asked::Threads(team.clone()))?;
        let own = self.own()?;
        self.team_of(&own, &team)?;
        Ok(crate::threads_held(
            &self.user,
            &team,
            &crate::saved_ids(&own),
        ))
    }

    /// The lines of the team's channels that the person saved. It fails
    /// as `threads` does.
    fn saved(&self, team: String) -> Result<Vec<Found>, String> {
        self.ask(Asked::Saved(team.clone()))?;
        let own = self.own()?;
        self.team_of(&own, &team)?;
        Ok(crate::saved_held(
            &self.user,
            &team,
            &crate::saved_ids(&own),
        ))
    }

    /// The conversations of the team that hold messages the person has
    /// not viewed on this device, each with how many: its channels, and
    /// the one with each teammate. What a teammate wrote to the person
    /// alone and could not be read is not counted: nothing is known of
    /// it. It fails as `threads` does.
    fn unread(&self, team: String) -> Result<Vec<Unread>, String> {
        self.ask(Asked::Unread(team.clone()))?;
        let own = self.own()?;
        let joined = self.team_of(&own, &team)?;
        if crate::directs_lack(&joined) {
            return self.lacks(Lack::Directs(team));
        }
        let Some(me) = fold::number(&self.user) else {
            return Ok(Vec::new());
        };
        let mut all = Vec::new();
        // (How far each conversation was read is asked of the device for all of them at once.)
        let mut lacking = None;
        for conversation in crate::channels_of(&team)
            .into_iter()
            .chain(crate::direct_of(me, &team))
        {
            let lines = crate::folded_held(&self.user, &team, &conversation, &BTreeSet::new());
            // (Where nobody else wrote, nothing is unread, and the device is not asked.)
            if fold::unread(&lines, me, &fold::Marks::new()).is_empty() {
                continue;
            }
            let marks = crate::with_held(&team, |held| held.marks.get(&conversation).cloned());
            let Some(marks) = marks else {
                lacking = Some(self.lacks(Lack::Marks(team.clone(), conversation)));
                continue;
            };
            let count = fold::unread(&lines, me, &marks).len() as u32;
            if count > 0 {
                all.push(Unread {
                    conversation,
                    count,
                });
            }
        }
        match lacking {
            Some(lacking) => lacking,
            None => Ok(all),
        }
    }

    /// How long a conversation keeps its messages, who may change that,
    /// and how much of what the person wrote there is past it.
    /// `conversation` as in `lines`. It fails as `lines` does.
    fn history(&self, team: String, conversation: String) -> Result<History, String> {
        self.ask(Asked::History(team.clone(), conversation.clone()))?;
        let (conversation, _) = self.conversation(&team, &conversation)?;
        Ok(crate::history_held(&self.user, &team, &conversation))
    }
}
