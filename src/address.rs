//! Asks for the server's address, and keeps it on the phone.

use std::rc::Rc;

use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly, Message,
    ffi::objc_msgSend,
    rc::{Retained, Weak},
    runtime::Sel,
    sel,
};
use objc2_foundation::{
    NSArray, NSData, NSError, NSHTTPURLResponse, NSOperationQueue, NSString, NSURL, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration, NSUserDefaults, ns_string,
};
use objc2_ui_kit::{
    NSLayoutConstraint, NSObjectUIAccessibility, UIBarButtonItem, UIBarButtonSystemItem, UIButton, UIColor,
    UIControlEvents, UIFont, UIFontTextStyleBody, UIKeyboardType, UILabel, UINavigationController,
    UIReturnKeyType, UITextAutocapitalizationType, UITextAutocorrectionType, UITextBorderStyle, UITextField,
    UITextFieldViewMode, UITextSpellCheckingType, UIViewController,
};

use crate::{
    screen::{ACCENT, PANEL, Place, TEXT, action, busy, button, column, empty, heading, paragraph, reveal},
    site::Site,
};

pub fn saved() -> Option<Site> {
    let address = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("server"))?;
    Site::read(&address.to_string()).ok()
}

pub fn save(site: &Site) {
    let address = NSString::from_str(site.as_str());
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&address), ns_string!("server"));
    }
}

/// The field is given back so that the keyboard can come up once the screen is there.
pub fn screen(
    now: Option<&Site>,
    done: impl Fn(Site) + 'static,
    mtm: MainThreadMarker,
) -> (Retained<UIViewController>, Retained<UITextField>) {
    let (screen, view) = empty(mtm);

    let field = UITextField::new(mtm);
    field.setText(now.map(|site| NSString::from_str(site.as_str())).as_deref());
    field.setPlaceholder(Some(ns_string!("https://example.com")));
    keyboard(&field, sel!(setKeyboardType:), UIKeyboardType::URL.0);
    keyboard(&field, sel!(setAutocapitalizationType:), UITextAutocapitalizationType::None.0);
    keyboard(&field, sel!(setAutocorrectionType:), UITextAutocorrectionType::No.0);
    keyboard(&field, sel!(setSpellCheckingType:), UITextSpellCheckingType::No.0);
    keyboard(&field, sel!(setReturnKeyType:), UIReturnKeyType::Go.0);
    field.setClearButtonMode(UITextFieldViewMode::WhileEditing);
    field.setBorderStyle(UITextBorderStyle::RoundedRect);
    field.setBackgroundColor(Some(&PANEL.ui()));
    field.setTextColor(Some(&TEXT.ui()));
    unsafe { field.setTintColor(Some(&ACCENT.ui())) };
    field.setFont(Some(&UIFont::preferredFontForTextStyle(unsafe { UIFontTextStyleBody })));
    field.setAccessibilityLabel(Some(ns_string!("Server address")), mtm);

    let trouble = paragraph("", mtm);
    unsafe { trouble.setTextColor(Some(&UIColor::systemRedColor())) };
    trouble.setHidden(true);

    let (from, here, done) = (Weak::from_retained(&field), Weak::from_retained(&screen), Rc::new(done));
    let connect = {
        let trouble = trouble.clone();
        move |button: &UIButton| {
            let Some(field) = from.load() else { return };
            match Site::read(&field.text().unwrap_or_default().to_string()) {
                Err(text) => say(&trouble, text),
                Ok(site) => {
                    trouble.setHidden(true);
                    try_it(&site, button, &trouble, here.clone(), done.clone());
                }
            }
        }
    };
    let connect = button("Connect", true, connect, mtm);
    // The keyboard's "Go" is the same as a tap on the button.
    let tapped = connect.clone();
    let go = action(
        move |_| {
            if tapped.isUserInteractionEnabled() {
                tapped.sendActionsForControlEvents(UIControlEvents::PrimaryActionTriggered);
            }
        },
        mtm,
    );
    field.addAction_forControlEvents(&go, UIControlEvents::EditingDidEndOnExit);

    let high = field.heightAnchor().constraintEqualToConstant(50.0);
    let text = "Type the web address you open it with in a browser. The app remembers it.";
    let parts = vec![
        heading("Where is your server?", mtm).into_super(),
        paragraph(text, mtm).into_super(),
        field.clone().into_super().into_super(),
        trouble.into_super(),
        connect.into_super().into_super(),
    ];
    column(&view, parts, Place::Top, mtm);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[high]), mtm);
    (screen, field)
}

/// Says what the keyboard for a field is like. A text field does not have these calls itself, it hands
/// them on, and `objc2`'s own functions for them panic in the checks because they look for them there.
fn keyboard(field: &UITextField, what: Sel, value: isize) {
    type Send = unsafe extern "C-unwind" fn(&UITextField, Sel, isize);
    let send = objc_msgSend as unsafe extern "C-unwind" fn();
    unsafe { std::mem::transmute::<unsafe extern "C-unwind" fn(), Send>(send)(field, what, value) }
}

/// The same screen over the one that is there, with a way to leave everything as it is.
pub fn change(over: &UIViewController, now: &Site, done: impl Fn(Site) + 'static, mtm: MainThreadMarker) {
    let below = Weak::new(over);
    let (close, done) = (below.clone(), Rc::new(done));
    let (screen, field) = screen(
        Some(now),
        move |site: Site| {
            let done = done.clone();
            let closed = RcBlock::new(move || done(site.clone()));
            if let Some(below) = below.load() {
                below.dismissViewControllerAnimated_completion(true, Some(&closed));
            }
        },
        mtm,
    );
    let cancel = UIBarButtonItem::initWithBarButtonSystemItem_primaryAction(
        UIBarButtonItem::alloc(mtm),
        UIBarButtonSystemItem::Cancel,
        Some(&action(
            move |_| {
                if let Some(below) = close.load() {
                    below.dismissViewControllerAnimated_completion(true, None);
                }
            },
            mtm,
        )),
    );
    screen.navigationItem().setLeftBarButtonItem(Some(&cancel));
    let sheet =
        UINavigationController::initWithRootViewController(UINavigationController::alloc(mtm), &screen);
    unsafe { sheet.view().expect("made with a screen").setTintColor(Some(&ACCENT.ui())) };
    let there = RcBlock::new(move || {
        field.becomeFirstResponder();
    });
    over.presentViewController_animated_completion(&sheet, true, Some(&there));
}

fn say(label: &UILabel, text: &str) {
    label.setText(Some(&NSString::from_str(text)));
    label.setHidden(false);
    reveal(label);
}

/// Whether somebody still looks at this screen: not after "Cancel", nor while it goes away.
fn is_open(screen: &Weak<UIViewController>) -> bool {
    screen.load().is_some_and(|screen| {
        let leaving = screen.navigationController().is_some_and(|sheet| sheet.isBeingDismissed());
        !leaving && screen.view().is_some_and(|view| view.window().is_some())
    })
}

/// Asks the server for its first page. Any page will do, also one that asks who you are.
fn try_it(
    site: &Site,
    button: &UIButton,
    trouble: &Retained<UILabel>,
    screen: Weak<UIViewController>,
    done: Rc<impl Fn(Site) + 'static>,
) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(site.as_str())) else {
        return say(trouble, "That does not look like a web address.");
    };
    busy(button, true);
    let (button, trouble) = (button.retain(), trouble.clone());
    let answered = RcBlock::new(move |_: *mut NSData, answer: *mut NSURLResponse, error: *mut NSError| {
        if !is_open(&screen) {
            return; // the answer comes too late, everything stays as it was
        }
        busy(&button, false);
        if let Some(error) = unsafe { error.as_ref() } {
            return say(&trouble, &error.localizedDescription().to_string());
        }
        let Some(answer) = (unsafe { answer.as_ref() }).and_then(|a| a.downcast_ref::<NSHTTPURLResponse>())
        else {
            return;
        };
        match answer.statusCode() {
            200..=399 | 401 | 403 => {}
            status => {
                let text =
                    format!("Something answers there, but only with error {status}. Is the address right?");
                return say(&trouble, &text);
            }
        }
        // It may have sent us on, to "www." for example. Where we ended up is the address to keep.
        let end = answer.URL().and_then(|url| url.absoluteString()).unwrap_or_default().to_string();
        match Site::read(&end) {
            Ok(site) => done(site),
            Err(text) => say(&trouble, text),
        }
    });
    let how = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    how.setTimeoutIntervalForRequest(15.0);
    unsafe {
        // The main queue: the answer is dealt with on the main thread, where the screen may be touched.
        let queue = NSOperationQueue::mainQueue();
        let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&how, None, Some(&queue));
        session.dataTaskWithURL_completionHandler(&url, &answered).resume();
        session.finishTasksAndInvalidate();
    }
}
