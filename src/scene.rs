//! The start: iOS hands the app its place on the screen, the app puts its first screen there.

use std::{cell::OnceCell, fs};

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSMutableDictionary, NSObject, NSObjectProtocol, NSString, NSURL, ns_string};
use objc2_ui_kit::{
    UIApplicationShortcutItem, UIResponder, UIScene, UISceneConnectionOptions, UISceneDelegate,
    UISceneSession, UIWindow, UIWindowScene, UIWindowSceneDelegate,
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
            let left = match (note, NSURL::from_file_path(library(NOTE))) {
                (Some(note), Some(file)) => unsafe { note.writeToURL_error(&file) }.is_ok(),
                _ => false,
            };
            if !left {
                forget(); // the one from before is for another page
            }
            moment(&format!("the app leaves the screen, with a page to come back to: {left}"));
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

/// What was noted when the app went away, if iOS ended it since. If it was swiped away, iOS gives it a new
/// window, and the note is for the old one. But so does 26.2 when it ended the app itself while the phone
/// was held sideways, and the phone is upright again: then its pictures of the app are still there.
/// (`didDiscardSceneSessions` is no help: it comes in both cases.)
fn took_with_it(session: &UISceneSession) -> Option<Retained<Note>> {
    let note = NSURL::from_file_path(library(NOTE)).and_then(|file| unsafe {
        NSMutableDictionary::<NSString, AnyObject>::dictionaryWithContentsOfURL(&file)
    });
    forget(); // for one start only: if that one fails, the next begins anew
    let there = note.is_some();
    let same = note.as_ref().and_then(|note| note.objectForKey(ns_string!("window")));
    let same = same.is_some_and(|window| window.downcast_ref() == Some(&*session.persistentIdentifier()));
    let pictures = in_app_switcher();
    moment(&format!("a note is there: {there}, for this window: {same}, iOS has pictures: {pictures}"));
    note.filter(|_| same || pictures).map(Retained::into_super)
}

/// When the app goes away, iOS puts pictures of its window for the app switcher into the app's own folder.
/// It deletes them when the app is swiped away. Nothing promises that: if they are ever elsewhere, the
/// window alone decides.
fn in_app_switcher() -> bool {
    let files = |folder| fs::read_dir(folder).into_iter().flatten().flatten();
    files(library("SplashBoard/Snapshots"))
        .filter(|window| window.file_name().to_string_lossy().starts_with("sceneID:"))
        .any(|window| files(window.path()).any(|picture| picture.path().is_file()))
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
