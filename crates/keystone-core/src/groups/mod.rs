//! Organisation of objects: member sets (frames designed together as one
//! member), groups (named sets of any objects, see [`group`]) and saved
//! rule-based selections (see [`rules`]).

pub mod group;
pub mod lock;
pub mod member_set;
pub mod rules;

pub use group::{GROUP_COLORS, Group, ObjectRef, ObjectSet};
pub use lock::{LockViolation, any_locked, lock_violation, object_label};
pub use member_set::{MemberSet, SetLayout, SetPiece};
pub use rules::{
    Condition, ConditionKind, DesignInfo, DesignStatus, Join, ObjectKind, Orientation, RuleCondition, RuleContext,
    SelectionRule, SupportKind, label_matches,
};
