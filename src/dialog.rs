//! What the page asks with `alert`, `confirm` and `prompt`, shown as the system's own alerts, and
//! the app's own short messages.

use std::{cell::Cell, rc::Rc};

use block2::RcBlock;
use objc2::{MainThreadMarker, Message, rc::Retained};
use objc2_foundation::{NSString, ns_string};
use objc2_ui_kit::{
    UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIViewController,
};

/// An answer the page waits for. WebKit ends the app when one is never given, so if nobody
/// answers, for whatever reason, `otherwise` is said when this goes away.
pub struct Answer<T: Clone> {
    give: Box<dyn Fn(T)>,
    otherwise: T,
    given: Cell<bool>,
}

impl<T: Clone> Answer<T> {
    pub fn new(otherwise: T, give: impl Fn(T) + 'static) -> Self {
        Self { give: Box::new(give), otherwise, given: Cell::new(false) }
    }

    fn give(&self, answer: T) {
        if !self.given.replace(true) {
            (self.give)(answer);
        }
    }
}

impl<T: Clone> Drop for Answer<T> {
    fn drop(&mut self) {
        self.give(self.otherwise.clone());
    }
}

/// The screen that is on top now.
pub fn top(from: &UIViewController) -> Retained<UIViewController> {
    let mut top = from.retain();
    while let Some(next) = top.presentedViewController().filter(|next| !next.isBeingDismissed()) {
        top = next;
    }
    top
}

pub fn tell(on: &UIViewController, title: &str, text: &str, mtm: MainThreadMarker) {
    let (title, text) = (NSString::from_str(title), NSString::from_str(text));
    let question = make(Some(&title), Some(&text), mtm);
    question.addAction(&choice(ns_string!("OK"), UIAlertActionStyle::Default, || {}, mtm));
    show(on, &question);
}

pub fn alert(on: &UIViewController, text: &NSString, answer: Answer<()>, mtm: MainThreadMarker) {
    let question = make(None, Some(text), mtm);
    question.addAction(&choice(ns_string!("OK"), UIAlertActionStyle::Default, move || answer.give(()), mtm));
    show(on, &question);
}

pub fn confirm(on: &UIViewController, text: &NSString, answer: Answer<bool>, mtm: MainThreadMarker) {
    let question = make(None, Some(text), mtm);
    let no = Rc::new(answer);
    let ok = no.clone();
    question.addAction(&choice(
        ns_string!("Cancel"),
        UIAlertActionStyle::Cancel,
        move || no.give(false),
        mtm,
    ));
    question.addAction(&choice(ns_string!("OK"), UIAlertActionStyle::Default, move || ok.give(true), mtm));
    show(on, &question);
}

pub fn prompt(
    on: &UIViewController,
    text: &NSString,
    start: Option<&NSString>,
    answer: Answer<Option<Retained<NSString>>>,
    mtm: MainThreadMarker,
) {
    let question = make(None, Some(text), mtm);
    question.addTextFieldWithConfigurationHandler(None);
    let field = question.textFields().and_then(|fields| fields.firstObject());
    if let Some(field) = &field {
        field.setText(start);
    }
    let no = Rc::new(answer);
    let ok = no.clone();
    let typed = move || ok.give(Some(field.as_ref().and_then(|field| field.text()).unwrap_or_default()));
    question.addAction(&choice(ns_string!("Cancel"), UIAlertActionStyle::Cancel, move || no.give(None), mtm));
    question.addAction(&choice(ns_string!("OK"), UIAlertActionStyle::Default, typed, mtm));
    show(on, &question);
}

fn make(
    title: Option<&NSString>,
    text: Option<&NSString>,
    mtm: MainThreadMarker,
) -> Retained<UIAlertController> {
    UIAlertController::alertControllerWithTitle_message_preferredStyle(
        title,
        text,
        UIAlertControllerStyle::Alert,
        mtm,
    )
}

fn choice(
    label: &NSString,
    style: UIAlertActionStyle,
    run: impl Fn() + 'static,
    mtm: MainThreadMarker,
) -> Retained<UIAlertAction> {
    UIAlertAction::actionWithTitle_style_handler(Some(label), style, Some(&RcBlock::new(move |_| run())), mtm)
}

fn show(on: &UIViewController, question: &UIAlertController) {
    top(on).presentViewController_animated_completion(question, true, None);
}
