//! The start: iOS hands the app its place on the screen, the app puts its first screen there.

use std::{cell::OnceCell, fs};

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSMutableDictionary, NSObject, NSObjectProtocol, NSString, NSURL, ns_string};
use objc2_ui_kit::{
    UIApplication, UIApplicationShortcutItem, UIResponder, UIScene, UISceneConnectionOptions,
    UISceneDelegate, UISceneSession, UIWindow, UIWindowScene, UIWindowSceneDelegate,
};

use crate::{
    address, crash, library, moment,
    screen::BACKGROUND,
    web::{Note, WebScreen},
};

define_class!(
    /// Named in Info.plist (`UISceneDelegateClassName`).
    #[unsafe(super(UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SceneDelegate"]
    #[ivars = OnceCell<Retained<UIWindow>>]
    pub struct SceneDelegate;

    impl SceneDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Retained<Self> {
            let this = this.set_ivars(OnceCell::new());
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for SceneDelegate {}

    unsafe impl UISceneDelegate for SceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(&self, scene: &UIScene, session: &UISceneSession, options: &UISceneConnectionOptions) {
            let Some(scene) = scene.downcast_ref::<UIWindowScene>() else { return };
            let mtm = self.mtm();
            let window = UIWindow::initWithWindowScene(UIWindow::alloc(mtm), scene);
            window.setBackgroundColor(Some(&BACKGROUND.ui()));
            let _ = self.ivars().set(window.clone()); // the window is gone when nobody holds it
            // Only in the checks' own build: fail on request, to see that the note is kept.
            #[cfg(debug_assertions)]
            assert!(!std::env::args().any(|a| a == "-panic"), "asked to");

            let page = took_with_it(session);
            let change = options.shortcutItem().is_some();
            if let Some(note) = crash::note() {
                let next = window.clone();
                let go_on = move || first_screen(&next, None, false, mtm);
                window.setRootViewController(Some(&crash::screen(note, go_on, mtm)));
                window.makeKeyAndVisible();
            } else {
                first_screen(&window, page, change, mtm);
            }
            moment("its window is there");
        }

        #[unsafe(method(sceneDidBecomeActive:))]
        fn in_front(&self, _scene: &UIScene) {
            if let Some(web) = self.web() {
                web.came_back();
            }
        }

        #[unsafe(method(sceneDidEnterBackground:))]
        fn away(&self, scene: &UIScene) {
            if let Some(web) = self.web() {
                web.went_away();
            }
            let note = self.web().and_then(|web| web.leave_note(&scene.session().persistentIdentifier()));
            moment(&format!("the app leaves the screen, with a page to come back to: {}", note.is_some()));
            match (note, NSURL::from_file_path(library(NOTE))) {
                (Some(note), Some(file)) => drop(unsafe { note.writeToURL_error(&file) }),
                _ => forget(),
            }
        }
    }

    unsafe impl UIWindowSceneDelegate for SceneDelegate {
        /// Press and hold the app's icon: "Change server address" is all there is (Info.plist).
        #[unsafe(method(windowScene:performActionForShortcutItem:completionHandler:))]
        fn shortcut(
            &self,
            _scene: &UIWindowScene,
            _item: &UIApplicationShortcutItem,
            done: &block2::DynBlock<dyn Fn(Bool)>,
        ) {
            if let Some(web) = self.web() {
                web.change_address();
            }
            done.call((Bool::YES,));
        }
    }
);

impl SceneDelegate {
    fn web(&self) -> Option<Retained<WebScreen>> {
        self.ivars().get()?.rootViewController()?.downcast::<WebScreen>().ok()
    }
}

/// The page to come back to, in the Library folder. iOS offers to keep such a note itself, but 26.2 does
/// not hand it back, and 27.2 sometimes hands back an old one.
const NOTE: &str = "page.plist";

pub fn forget() {
    let _ = fs::remove_file(library(NOTE));
}

/// What was noted when the app went away, if iOS ended it since.
fn took_with_it(session: &UISceneSession) -> Option<Retained<Note>> {
    let note = NSURL::from_file_path(library(NOTE)).and_then(|file| unsafe {
        NSMutableDictionary::<NSString, AnyObject>::dictionaryWithContentsOfURL(&file)
    });
    forget(); // for one start only: if that one fails, the next begins anew
    let there = note.is_some();
    let note = note.filter(|note| {
        let window = note.objectForKey(ns_string!("window"));
        window.is_some_and(|window| window.downcast_ref() == Some(&*session.persistentIdentifier()))
    });
    moment(&format!("a note is there: {there}, for this window: {}", note.is_some()));
    note.map(Retained::into_super)
}

/// The app has just opened at the page of a note, and now iOS says that it had been swiped away.
pub fn begin_anew(app: &UIApplication) {
    let Some(scene) = app.connectedScenes().anyObject() else { return };
    let Some(delegate) = scene.delegate() else { return };
    let Some(delegate) = AsRef::<AnyObject>::as_ref(&*delegate).downcast_ref::<SceneDelegate>() else {
        return;
    };
    if let (Some(web), Some(window)) = (delegate.web(), delegate.ivars().get())
        && web.just_reopened()
    {
        web.let_go();
        first_screen(window, None, false, delegate.mtm());
    }
}

/// The server's page, or before all else the question where that is.
fn first_screen(
    window: &Retained<UIWindow>,
    note: Option<Retained<Note>>,
    change: bool,
    mtm: MainThreadMarker,
) {
    if let Some(site) = address::saved() {
        let web = WebScreen::new(site, note, mtm);
        window.setRootViewController(Some(&web));
        window.makeKeyAndVisible();
        if change {
            web.change_address();
        }
        return;
    }
    let next = window.clone();
    let done = move |site| {
        address::save(&site);
        first_screen(&next, None, false, mtm);
    };
    let (screen, field) = address::screen(None, done, mtm);
    window.setRootViewController(Some(&screen));
    window.makeKeyAndVisible();
    field.becomeFirstResponder();
}
