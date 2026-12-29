//! The start: iOS hands the app its place on the screen, the app puts its first screen there.

use std::{cell::OnceCell, fs};

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{
    NSDictionary, NSMutableDictionary, NSObject, NSObjectProtocol, NSString, NSURL, NSUserActivity, ns_string,
};
use objc2_ui_kit::{
    UIApplicationShortcutItem, UIResponder, UIScene, UISceneConnectionOptions, UISceneDelegate,
    UISceneSession, UIWindow, UIWindowScene, UIWindowSceneDelegate,
};

use crate::{address, crash, library, moment, screen::BACKGROUND, web::WebScreen};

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

            let state = took_with_it(session);
            let change = options.shortcutItem().is_some();
            if let Some(note) = crash::note() {
                let next = window.clone();
                let go_on = move || first_screen(&next, None, false, mtm);
                window.setRootViewController(Some(&crash::screen(note, go_on, mtm)));
                window.makeKeyAndVisible();
            } else {
                first_screen(&window, state, change, mtm);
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
            let note = self.note(scene);
            moment(&format!("the app leaves the screen, with a page to come back to: {}", note.is_some()));
            let path = library(NOTE);
            match (note, NSURL::from_file_path(&path)) {
                (Some(note), Some(file)) => drop(unsafe { note.writeToURL_error(&file) }),
                _ => drop(fs::remove_file(path)),
            }
        }

        /// iOS asks for the same, to hand it back if it ends the app itself.
        #[unsafe(method_id(stateRestorationActivityForScene:))]
        fn state(&self, scene: &UIScene) -> Option<Retained<NSUserActivity>> {
            moment("iOS asks for a note");
            self.note(scene).map(|note| {
                let activity = NSUserActivity::initWithActivityType(NSUserActivity::alloc(), ns_string!("page"));
                unsafe { activity.setUserInfo(Some(note.cast_unchecked())) };
                activity
            })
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

    /// Where the app is, for the next start.
    fn note(&self, scene: &UIScene) -> Option<Retained<Note>> {
        self.web()?.leave_note(&scene.session().persistentIdentifier())
    }
}

type Note = NSDictionary<NSString, AnyObject>;

/// Our own copy of it, in the Library folder: not every iOS hands back what it was given.
const NOTE: &str = "page.plist";

/// The page to come back to, if iOS ended the app while it was away. When the app is swiped away in
/// the app switcher, iOS gives it a new window the next time, and the note is for the old one.
fn took_with_it(session: &UISceneSession) -> Option<Retained<NSDictionary>> {
    let path = library(NOTE);
    let ours = NSURL::from_file_path(&path).and_then(|file| unsafe {
        NSMutableDictionary::<NSString, AnyObject>::dictionaryWithContentsOfURL(&file)
    });
    let _ = fs::remove_file(path); // for one start only: if that one fails, the next begins anew
    let there = ours.is_some();
    let ours = ours.filter(|note| {
        let window = note.objectForKey(ns_string!("window"));
        window.is_some_and(|window| window.downcast_ref() == Some(&*session.persistentIdentifier()))
    });
    let theirs = session.stateRestorationActivity().and_then(|activity| activity.userInfo());
    moment(&format!(
        "our own note is there: {there}, for this window: {}; iOS hands one back: {}",
        ours.is_some(),
        theirs.is_some()
    ));
    ours.map(|note| unsafe { Retained::cast_unchecked(note) }).or(theirs)
}

/// The server's page, or before all else the question where that is.
fn first_screen(
    window: &Retained<UIWindow>,
    state: Option<Retained<NSDictionary>>,
    change: bool,
    mtm: MainThreadMarker,
) {
    if let Some(site) = address::saved() {
        let web = WebScreen::new(site, state, mtm);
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
