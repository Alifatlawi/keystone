//! The docked table editor: one tab per input table (joints, frames, areas,
//! properties, loads, cases, combinations) and per result table, under the
//! model windows.
//!
//! * Cells are edited in display units (double-click, or right-click for
//!   choices); Enter or leaving the cell applies the change as one undoable
//!   edit; invalid text is shown with an error tooltip and not applied.
//! * Rows of the joint, frame and area tables *are* the model selection:
//!   selecting rows selects the objects in the model windows and the other way
//!   round (the first selected row scrolls into view).
//! * Rows can be filtered by text or to the selection, sorted by any column,
//!   copied as tab-separated text (named objects with their stable ID) and
//!   pasted back from a spreadsheet.
//! * Tables and table sets export to Excel or CSV, and edited workbooks
//!   import with a change preview as one undoable step (`exchange_ui`).
//! * Rows are built once per model/results revision and drawn virtualised, so
//!   tables with tens of thousands of rows stay responsive.

mod editor;
mod editor_ui;
pub(crate) mod exchange_ui;
pub mod parse;
pub mod paste;
mod results;
pub(crate) mod results_window;
pub mod schema;

use crate::state::{Selection, State};
use eframe::egui::{
    self, Align, Event, Key, Layout, Modifiers, Rect, RichText, Role, Sense, Ui, WidgetInfo,
};
use egui_extras::{Column, TableBuilder};
use keystone_core::{GroupId, Model, ResultSource, SelectionRuleId, UnitSystem};
use schema::*;
use std::collections::{BTreeSet, HashMap};

pub use editor::*;
