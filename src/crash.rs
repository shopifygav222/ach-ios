//! If our Rust code panics, the message is kept and the next start shows it, once.
//!
//! It cannot catch: errors raised inside Apple's code (Objective-C exceptions), memory faults,
//! the app being ended by iOS (memory, time, a wrong signature), and crashes of the web page,
//! which lives in its own process.

use std::{backtrace::Backtrace, fs, panic, path::PathBuf, sync::OnceLock};

use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::NSString;
use objc2_ui_kit::{
    UIContentSizeCategoryAdjusting, UIEdgeInsets, UIFont, UIFontTextStyleBody, UIPasteboard, UITextView,
    UIViewController,
};

use crate::{
    library,
    screen::{PANEL, Place, TEXT, button, column, empty, heading, relabel},
};

static NOTE: OnceLock<PathBuf> = OnceLock::new();

/// To be called first. The note goes into the app's own Library folder.
pub fn keep_notes() {
    let _ = NOTE.set(library("crash.txt"));
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if let Some(path) = NOTE.get() {
            // A note that nobody has seen yet is not written over: the first failure says more.
            if !path.exists() {
                let _ = fs::write(path, format!("{info}\n\n{}", Backtrace::force_capture()));
            }
        }
        usual(info);
    }));
}

/// The note of an earlier start, if there is one. It stays until it was shown and "Continue" tapped.
pub fn note() -> Option<String> {
    fs::read_to_string(NOTE.get()?).ok()
}

pub fn screen(note: String, go_on: impl Fn() + 'static, mtm: MainThreadMarker) -> Retained<UIViewController> {
    let (screen, view) = empty(mtm);
    let text = NSString::from_str(&note);
    let body = UITextView::new(mtm);
    body.setText(Some(&text));
    body.setEditable(false);
    body.setAdjustsFontForContentSizeCategory(true);
    body.setFont(Some(&UIFont::preferredFontForTextStyle(unsafe { UIFontTextStyleBody })));
    body.setTextColor(Some(&TEXT.ui()));
    body.setBackgroundColor(Some(&PANEL.ui()));
    body.setTextContainerInset(UIEdgeInsets { top: 16.0, left: 12.0, bottom: 16.0, right: 12.0 });
    body.heightAnchor().constraintGreaterThanOrEqualToConstant(120.0).setActive(true);

    let copy = move |button: &_| {
        unsafe { UIPasteboard::generalPasteboard().setString(Some(&text)) };
        relabel(button, "Copied");
    };
    let go_on = move |_: &_| {
        if let Some(path) = NOTE.get() {
            let _ = fs::remove_file(path);
        }
        go_on();
    };
    let parts = vec![
        heading("The app stopped by itself last time", mtm).into_super(),
        body.into_super().into_super(),
        button("Copy", false, copy, mtm).into_super().into_super(),
        button("Continue", true, go_on, mtm).into_super().into_super(),
    ];
    column(&view, parts, Place::Fill, mtm);
    screen
}
