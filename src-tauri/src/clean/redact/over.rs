use super::content::{decode, Walker};
use super::{lists, visible_box};
use lopdf::{Document, ObjectId};

pub fn text_under_shapes(doc: &Document, page: ObjectId) -> Option<bool> {
    let ops = decode(doc, page).ok()?;
    let res = lists::page_lists(doc, page);
    let mut w = Walker::new(doc, &[], false, visible_box(doc, page)?, false);
    w.look_under_shapes(ops, &res).ok()?
}
