#![allow(dead_code)]
include!(concat!(env!("OUT_DIR"), "/app.rs"));

use std::{cell::RefCell, path::Path};

thread_local! {
    static IN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn room(length: usize) -> *mut u8 {
    IN.with_borrow_mut(|b| {
        b.clear();
        b.resize(length, 0);
        b.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn plan() -> usize {
    let asked = IN.with_borrow(|b| String::from_utf8_lossy(b).into_owned());
    let (file, words) = asked.split_once('\n').unwrap_or(("", &asked));
    let answer = serde_json::to_vec(&engines::say::plan(words, &[Path::new(file)])).unwrap_or_default();
    OUT.with_borrow_mut(|b| {
        *b = answer;
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn answer() -> *const u8 {
    OUT.with_borrow(|b| b.as_ptr())
}
