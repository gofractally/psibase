//! The plugin's live schema (`union_vote_client_api::live`), answered from
//! what the plugin holds ([`crate::picture`]) and from nothing else: a
//! resolver never waits and asks nobody. What it is asked for and is not
//! held it NOTES ([`Root::needs`]) and answers null for the moment; whoever
//! runs the query has that read and runs it once more.

use crate::api::live::{self, Action, Member, Motion, Union, Vote};
use crate::picture::{self, MemberHeld, MotionHeld, Need, Slot, UnionHeld};
use crate::{account_number, number_text};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

// THE `///` LINES OF THIS TYPE AND OF ITS RESOLVER ARE PUBLISHED.

/// A motion: what a union's members vote on. Kept current where the
/// account is told of its union's motions (see `motions`).
#[derive(Clone, psio::GraphqlObject)]
#[graphql(name = "Motion", complex)]
pub struct MotionSaid {
    #[graphql(flatten)]
    said: Motion,
    #[graphql(skip)]
    held: Rc<MotionHeld>,
    /// What the query asked for that is not held: the root's.
    #[graphql(skip)]
    needs: Rc<RefCell<BTreeSet<Need>>>,
}

#[psio::graphql_object(complex)]
impl MotionSaid {
    /// What it sends when it is carried out. Of a motion the plugin only
    /// heard of this is read once, by the motion's id, when a query
    /// selects it; it fails with why that read failed.
    fn actions(&self) -> Result<Vec<Action>, String> {
        if !self.held.args {
            if let Some(why) = picture::args_failed(self.held.id) {
                return Err(why);
            }
            // (Noted: whoever runs the query has it read, and runs it once more.)
            self.needs.borrow_mut().insert(Need::Motion(self.held.id));
            return Ok(Vec::new());
        }
        Ok(self
            .held
            .actions
            .iter()
            .map(|action| Action {
                sender: action.sender.clone(),
                service: action.service.clone(),
                method: action.method.clone(),
                raw_data: action.raw_data.clone(),
            })
            .collect())
    }
}

pub struct Root {
    /// The signed-in account's number; 0: nobody.
    ///
    /// AN ACCOUNT IS A NUMBER, AND IS COMPARED AS ONE: whether a member, a
    /// voter or a mover is the signed-in account is said by two numbers,
    /// never by two texts (gofractally/psibase#2718).
    user: u64,
    needs: Rc<RefCell<BTreeSet<Need>>>,
    /// The answer has something in it that nothing keeps current: a union,
    /// or a motion of one, whose changes this account is not told.
    not_followed: Cell<bool>,
}

impl Root {
    /// A root for the account `user` (the host's text of it; empty: nobody).
    pub fn of(user: &str) -> Root {
        Root {
            user: account_number(user).unwrap_or(0),
            needs: Rc::default(),
            not_followed: Cell::new(false),
        }
    }

    /// What the query asked for that is not held.
    pub fn needs(&self) -> BTreeSet<Need> {
        self.needs.borrow().clone()
    }

    /// Whether the answer has something in it that nothing keeps current.
    pub fn not_followed(&self) -> bool {
        self.not_followed.get()
    }

    fn need(&self, need: Need) {
        self.needs.borrow_mut().insert(need);
    }

    fn signed_in(&self) -> Result<(), String> {
        match self.user {
            0 => Err(live::NOT_SIGNED_IN.to_string()),
            _ => Ok(()),
        }
    }

    fn member(&self, member: &MemberHeld) -> Member {
        Member {
            account: member.account.text.clone(),
            number: number_text(&member.account.text),
            votes: member.votes,
            you: self.user != 0 && member.account.number == self.user,
        }
    }

    fn union_said(&self, union: &UnionHeld) -> Union {
        let yours = union.votes_of(self.user).filter(|_| self.user != 0);
        // THE SERVICE TELLS A UNION'S CHANGES TO ITS MEMBERS AND TO THE UNION: a union read by anybody else
        // is as of its read.
        if yours.is_none() && union.account.number != self.user {
            self.not_followed.set(true);
        }
        Union {
            account: union.account.text.clone(),
            number: number_text(&union.account.text),
            members: union.members.iter().map(|m| self.member(m)).collect(),
            total_votes: union.total_votes,
            needed: union.needed,
            period: union.period,
            governed: union.governed,
            changes: union.changes,
            changed: union.changed.clone(),
            yours: yours.unwrap_or(0),
        }
    }

    /// A motion that is held, as a view is answered it.
    fn motion_said(&self, motion: &Rc<MotionHeld>) -> MotionSaid {
        let mine = |account: u64| self.user != 0 && account == self.user;
        let said = Motion {
            id: motion.id.to_string(),
            union: motion.union.text.clone(),
            union_number: number_text(&motion.union.text),
            proposer: motion.proposer.text.clone(),
            title: motion.title.clone(),
            opened: motion.opened.clone(),
            closes: motion.closes.clone(),
            votes: motion
                .votes
                .iter()
                .map(|vote| Vote {
                    member: vote.member.text.clone(),
                    number: number_text(&vote.member.text),
                    yes: vote.yes,
                    votes: vote.votes,
                    when: vote.when.clone(),
                })
                .collect(),
            not_voted: motion.not_voted.iter().map(|m| self.member(m)).collect(),
            yes: motion.yes,
            no: motion.no,
            total: motion.total,
            needed: motion.needed,
            passed: motion.passed,
            cannot_pass: motion.cannot_pass,
            executed: motion.executed,
            closed: motion.closed,
            state: motion.state.clone(),
            ended: motion.ended.clone(),
            seconds_left: motion.seconds_left,
            voted: motion
                .votes
                .iter()
                .find(|vote| mine(vote.member.number))
                .map_or("", |vote| if vote.yes { "yes" } else { "no" })
                .to_string(),
            you_moved: mine(motion.proposer.number),
        };
        MotionSaid {
            said,
            held: motion.clone(),
            needs: self.needs.clone(),
        }
    }

    /// A union that is held, by its number. Ok(None): the chain has none,
    /// or it is not held yet (noted).
    fn union_held(&self, account: u64) -> Result<Option<std::rc::Rc<UnionHeld>>, String> {
        match picture::union(account) {
            Some(Slot::Found(union)) => Ok(Some(union)),
            Some(Slot::Absent) => Ok(None),
            Some(Slot::Failed(why)) => Err(why),
            None => {
                self.need(Need::Union(account));
                Ok(None)
            }
        }
    }

    /// Whether the signed-in account is told what happens at the union
    /// `account`: it is one of its members as they are held, or the union.
    fn told_of(&self, account: u64) -> bool {
        self.user != 0
            && (account == self.user
                || matches!(picture::union(account), Some(Slot::Found(union))
                    if union.votes_of(self.user).is_some()))
    }

    /// The motions `ids` as they are held, in that order. (Each is held
    /// where its union's list is; one the chain no longer keeps is left out.)
    fn motions_said(&self, ids: &[u64]) -> Vec<MotionSaid> {
        ids.iter()
            .filter_map(|id| match picture::motion(*id) {
                Some(Slot::Found(motion)) => Some(self.motion_said(&motion)),
                _ => None,
            })
            .collect()
    }

    /// The signed-in account's unions, by their numbers. Ok(None): not
    /// held yet (noted).
    fn mine(&self) -> Result<Option<Vec<u64>>, String> {
        self.signed_in()?;
        match picture::mine() {
            Some(Slot::Found(unions)) => Ok(Some(unions)),
            Some(Slot::Absent) => Ok(Some(Vec::new())),
            Some(Slot::Failed(why)) => Err(why),
            None => {
                self.need(Need::Mine);
                Ok(None)
            }
        }
    }
}

fn account(text: &str) -> Result<u64, String> {
    account_number(text).ok_or_else(|| format!("{text:?} is not an account"))
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The unions the signed-in account is a member of, in the chain's
    /// order; null where they were not read yet. Kept current: the account
    /// is told when the members of a union it is in change. It fails with
    /// `not-signed-in` if nobody is signed in, else with why the read
    /// failed.
    fn unions(&self) -> Result<Option<Vec<Union>>, String> {
        let Some(unions) = self.mine()? else {
            return Ok(None);
        };
        let mut said = Vec::with_capacity(unions.len());
        for account in unions {
            if let Some(union) = self.union_held(account)? {
                said.push(self.union_said(&union));
            }
        }
        Ok(Some(said))
    }

    /// One union, by its account (its name, or the text of its number);
    /// null: the account has no union, or it was not read yet. Kept
    /// current for a member of it and for the union itself; for anybody
    /// else it is as of the plugin's last read. It fails with why the read
    /// failed.
    fn union(&self, account: String) -> Result<Option<Union>, String> {
        let asked = self::account(&account)?;
        Ok(self.union_held(asked)?.map(|union| self.union_said(&union)))
    }

    /// The motions kept for a union, the newest first: every open one, and
    /// the last that ended. null: they were not read yet. Kept current for
    /// a member of the union and for the union itself (each motion opened,
    /// each vote and each end is told to them); for anybody else as of the
    /// plugin's last read. A motion's time left, and that its voting
    /// period is over, are as of the newest time of the chain the plugin
    /// heard: it has no clock.
    fn motions(&self, union: String) -> Result<Option<Vec<MotionSaid>>, String> {
        let asked = self::account(&union)?;
        // (A union's motions are read with the union.)
        match picture::union(asked) {
            None => {
                self.need(Need::Union(asked));
                return Ok(None);
            }
            Some(Slot::Failed(why)) => return Err(why),
            Some(_) => {}
        }
        if !self.told_of(asked) {
            self.not_followed.set(true);
        }
        match picture::motions_of(asked) {
            Some(ids) => Ok(Some(self.motions_said(&ids))),
            None => Ok(None),
        }
    }

    /// One motion, by its number in digits; null: there is none, or it was
    /// not read yet. Kept current where its union is held and the account
    /// is a member of it or the union itself; else as of the plugin's last
    /// read. Its time left is as `motions` says.
    fn motion(&self, id: String) -> Result<Option<MotionSaid>, String> {
        let id: u64 = id
            .parse()
            .map_err(|_| format!("{id:?} is not a motion's number"))?;
        match picture::motion(id) {
            Some(Slot::Found(motion)) => {
                if !self.told_of(motion.union.number) {
                    self.not_followed.set(true);
                }
                Ok(Some(self.motion_said(&motion)))
            }
            Some(Slot::Absent) => {
                self.not_followed.set(true);
                Ok(None)
            }
            Some(Slot::Failed(why)) => Err(why),
            None => {
                self.not_followed.set(true);
                self.need(Need::Motion(id));
                Ok(None)
            }
        }
    }

    /// The motions that wait for the signed-in account's vote: open,
    /// within their voting period as of the newest time of the chain the
    /// plugin heard, in a union the account is a member of, and not voted
    /// on by it. The newest first. null: they were not read yet. Kept
    /// current: the account is told of the motions of its unions. It fails
    /// as `unions` does.
    fn awaiting(&self) -> Result<Option<Vec<MotionSaid>>, String> {
        let Some(unions) = self.mine()? else {
            return Ok(None);
        };
        let mut waiting = Vec::new();
        for account in unions {
            if !self.told_of(account) {
                self.not_followed.set(true);
            }
            for id in picture::motions_of(account).unwrap_or_default() {
                if let Some(Slot::Found(motion)) = picture::motion(id) {
                    let voted = motion
                        .votes
                        .iter()
                        .any(|vote| vote.member.number == self.user);
                    // (`closed`: it ended, or its voting period is over.)
                    if !motion.closed && !voted {
                        waiting.push((motion.id, self.motion_said(&motion)));
                    }
                }
            }
        }
        waiting.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(Some(
            waiting.into_iter().map(|(_, motion)| motion).collect(),
        ))
    }
}
