//! The screen with the server's pages: one web view that stays until the server's address changes.

use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    ptr::{self, NonNull},
    time::{Duration, Instant},
};

use block2::{DynBlock, RcBlock};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, extern_class, extern_methods,
    msg_send,
    rc::{Allocated, Retained, Weak},
    runtime::{AnyObject, Bool, ProtocolObject},
    sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSArray, NSDate, NSDictionary, NSError, NSHTTPURLResponse, NSNotification, NSNotificationCenter,
    NSNumber, NSObject, NSObjectProtocol, NSString, NSTimer, NSURL, NSURLErrorCancelled,
    NSURLErrorClientCertificateRequired, NSURLErrorDomain, NSURLErrorNotConnectedToInternet,
    NSURLErrorSecureConnectionFailed, NSURLRequest, ns_string,
};
use objc2_ui_kit::{
    NSTextAlignment, UIAction, UIActivityIndicatorView, UIActivityIndicatorViewStyle, UIApplication,
    UIApplicationState, UIButton, UIColor, UIContextMenuConfiguration, UIFontTextStyleTitle1, UIImage,
    UIImageSymbolConfiguration, UIImageView, UIImpactFeedbackGenerator, UIImpactFeedbackStyle,
    UIKeyboardDidShowNotification, UIKeyboardWillShowNotification, UIMenu, UIMenuElement,
    UINotificationFeedbackGenerator, UINotificationFeedbackType, UIResponder, UIScrollView,
    UIScrollViewContentInsetAdjustmentBehavior, UIScrollViewDelegate, UIScrollViewIndicatorStyle, UIView,
    UIViewAnimationOptions, UIViewAutoresizing, UIViewContentMode, UIViewController,
    UIViewControllerTransitionCoordinator, UIViewControllerTransitionCoordinatorContext,
};
use objc2_web_kit::{
    WKBackForwardList, WKDownload, WKFrameInfo, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKScriptMessage,
    WKScriptMessageHandler, WKUIDelegate, WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
    WKWebViewConfiguration, WKWindowFeatures,
};

use crate::{
    address,
    dialog::{self, Answer},
    download::Downloads,
    moment,
    screen::{ACCENT, BACKGROUND, Place, busy, button, column, heading, paragraph},
    site::Site,
};

/// See `leave_note`.
pub type Note = NSDictionary<NSString, AnyObject>;

/// How many seconds a page may take to begin, once it is asked for.
const PATIENCE: f64 = 20.0;

extern_class!(
    /// `objc2-web-kit` knows this class only as it is on the Mac. This is the iPhone's, with the
    /// calls the app makes.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WKWebView"]
    pub struct WebView;
);

impl WebView {
    extern_methods!(
        #[unsafe(method(initWithFrame:configuration:))]
        #[unsafe(method_family = init)]
        fn init(
            this: Allocated<Self>,
            frame: CGRect,
            configuration: &WKWebViewConfiguration,
        ) -> Retained<Self>;

        #[unsafe(method(scrollView))]
        fn scroll_view(&self) -> Retained<UIScrollView>;

        #[unsafe(method(setUnderPageBackgroundColor:))]
        fn set_under_page_background(&self, color: Option<&UIColor>);

        /// Not documented by Apple, nor is the next: how Safari turns a page. See `turns`.
        #[unsafe(method(_beginAnimatedResizeWithUpdates:))]
        fn begin_turn(&self, resize: &DynBlock<dyn Fn()>);

        #[unsafe(method(_endAnimatedResize))]
        fn end_turn(&self);

        #[unsafe(method(setAllowsBackForwardNavigationGestures:))]
        fn set_swipe_back(&self, on: bool);

        #[unsafe(method(setNavigationDelegate:))]
        fn set_navigation_delegate(&self, delegate: Option<&ProtocolObject<dyn WKNavigationDelegate>>);

        #[unsafe(method(setUIDelegate:))]
        fn set_ui_delegate(&self, delegate: Option<&ProtocolObject<dyn WKUIDelegate>>);

        #[unsafe(method(loadRequest:))]
        fn load(&self, request: &NSURLRequest) -> Option<Retained<WKNavigation>>;

        #[unsafe(method(reload))]
        fn reload(&self) -> Option<Retained<WKNavigation>>;

        #[unsafe(method(configuration))]
        fn configuration(&self) -> Retained<WKWebViewConfiguration>;

        #[unsafe(method(URL))]
        fn url(&self) -> Option<Retained<NSURL>>;

        #[unsafe(method(backForwardList))]
        fn way_here(&self) -> Retained<WKBackForwardList>;

        /// The page, the way there and how far it is scrolled, for `set_state`.
        #[unsafe(method(interactionState))]
        fn state(&self) -> Option<Retained<AnyObject>>;

        /// The object must come from `state`.
        #[unsafe(method(setInteractionState:))]
        unsafe fn set_state(&self, state: &AnyObject);
    );
}

pub struct Inner {
    site: Site,
    web: OnceCell<Retained<WebView>>,
    downloads: OnceCell<Retained<Downloads>>,
    /// Lies over the page behind the clock, see `cover_clock`.
    strip: OnceCell<Retained<UIView>>,
    /// How far down the page was when the keyboard came, and whether it has moved since.
    before_keyboard: Cell<(f64, bool)>,
    /// The phone is being turned, and the web view gets its new size in `turns`.
    turning: Cell<bool>,
    /// Whether there is a page.
    arrived: Cell<bool>,
    /// Addresses that brought an error, or the page that asks to be paired: none to come back to.
    bad: RefCell<HashSet<String>>,
    /// What "Try again" asks for: the last page that was wanted.
    wanted: RefCell<Option<Retained<NSURL>>>,
    /// Lies over the page until it stands still.
    curtain: RefCell<Option<Retained<UIView>>>,
    /// Lies over the page while there is none to show.
    cover: RefCell<Option<Retained<UIView>>>,
    again: RefCell<Option<Retained<UIButton>>>,
    wheel: RefCell<Option<Retained<UIView>>>,
    /// Runs while a page has been asked for and nothing of it has come.
    waiting: RefCell<Option<Retained<NSTimer>>>,
    /// It ran out. If that page still comes, nobody waits for it any more.
    gave_up: Cell<bool>,
    /// When iOS last threw the page away, and whether that is still to be put right.
    thrown_away: Cell<Option<Instant>>,
    stale: Cell<bool>,
}

define_class!(
    #[unsafe(super(UIViewController, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WebScreen"]
    #[ivars = Inner]
    pub struct WebScreen;

    unsafe impl NSObjectProtocol for WebScreen {}

    unsafe impl WKNavigationDelegate for WebScreen {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn may_go(
            &self,
            _web: &WebView,
            action: &WKNavigationAction,
            decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            decide.call((self.where_to(action),));
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn may_show(
            &self,
            _web: &WebView,
            answer: &WKNavigationResponse,
            decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            decide.call((self.what_came(answer),));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn link_is_download(&self, _web: &WebView, _action: &WKNavigationAction, download: &WKDownload) {
            self.downloads().take(download);
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn answer_is_download(&self, _web: &WebView, answer: &WKNavigationResponse, download: &WKDownload) {
            if unsafe { answer.isForMainFrame() } {
                self.no_new_page();
            }
            self.downloads().take(download);
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn started(&self, _web: &WebView, _navigation: Option<&WKNavigation>) {
            self.show_wheel();
            self.wait();
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn arrived(&self, _web: &WebView, _navigation: Option<&WKNavigation>) {
            moment("the page begins");
            self.stop_waiting();
            self.ivars().arrived.set(true);
            self.uncover();
            // `ready` (page.js) opens the curtain. But a page can hang half way, and what there is
            // of it is better than the dark.
            let this = Weak::new(self);
            let open = RcBlock::new(move |_| {
                if let Some(this) = this.load() {
                    this.open_curtain();
                }
            });
            unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0, false, &open) };
        }

        /// `ready` was sooner, but not every page has our script: a bare error is no HTML.
        #[unsafe(method(webView:didFinishNavigation:))]
        fn all_there(&self, _web: &WebView, _navigation: Option<&WKNavigation>) {
            self.hide_wheel();
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(&self, _web: &WebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            moment(&format!("no page: {} {}", error.domain(), error.code()));
            self.stop_waiting();
            if !self.ivars().gave_up.replace(false) {
                self.went_wrong(error);
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn failed_half_way(&self, _web: &WebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            self.went_wrong(error);
        }

        /// iOS ends the page's own process when memory is short, mostly while the app is away.
        /// What is left is an empty screen.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn page_thrown_away(&self, _web: &WebView) {
            self.stop_waiting();
            self.close_curtain();
            self.ivars().arrived.set(false);
            let before = self.ivars().thrown_away.replace(Some(Instant::now()));
            if before.is_some_and(|then| then.elapsed() < Duration::from_secs(10)) {
                self.cover(
                    "exclamationmark.triangle",
                    "This page keeps stopping",
                    "It stopped twice in a row.",
                );
            } else if UIApplication::sharedApplication(self.mtm()).applicationState()
                == UIApplicationState::Active
            {
                self.once_more();
            } else {
                self.ivars().stale.set(true);
            }
        }
    }

    unsafe impl WKUIDelegate for WebScreen {
        /// A link or a script wants a new window. The app has one: our own pages open in it.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(
            &self,
            web: &WebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WebView>> {
            let request = unsafe { action.request() };
            if let Some(url) = request.URL() {
                if self.is_ours(&url) {
                    web.load(&request);
                } else {
                    self.open_outside(&url);
                }
            }
            None
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(&self, _web: &WebView, text: &NSString, _frame: &WKFrameInfo, done: &DynBlock<dyn Fn()>) {
            let done = done.copy();
            dialog::alert(self, text, Answer::new((), move |()| done.call(())), self.mtm());
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _web: &WebView,
            text: &NSString,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(Bool)>,
        ) {
            let done = done.copy();
            dialog::confirm(
                self,
                text,
                Answer::new(false, move |yes| done.call((Bool::new(yes),))),
                self.mtm(),
            );
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _web: &WebView,
            text: &NSString,
            start: Option<&NSString>,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            let done = done.copy();
            let give = move |typed: Option<Retained<NSString>>| {
                done.call((typed.as_ref().map_or(ptr::null(), Retained::as_ptr).cast_mut(),));
            };
            dialog::prompt(self, text, start, Answer::new(None, give), self.mtm());
        }

        /// Asked when a link is pressed and held that has a picture under the finger; for others page.js
        /// says no.
        #[unsafe(method(webView:contextMenuConfigurationForElement:completionHandler:))]
        fn linked_picture_held(
            &self,
            _web: &WebView,
            _element: &AnyObject,
            done: &DynBlock<dyn Fn(*mut UIContextMenuConfiguration)>,
        ) {
            done.call((Retained::as_ptr(&picture_menu(self.mtm())).cast_mut(),));
        }
    }

    unsafe impl UIScrollViewDelegate for WebScreen {
        #[unsafe(method(scrollViewDidScroll:))]
        fn scrolled(&self, scroll: &UIScrollView) {
            let (before, moved) = self.ivars().before_keyboard.get();
            self.ivars().before_keyboard.set((before, moved || scroll.contentOffset().y != before));
            self.cover_clock();
        }
    }

    impl WebScreen {
        #[unsafe(method(viewSafeAreaInsetsDidChange))]
        fn clock_changed(&self) {
            let () = unsafe { msg_send![super(self), viewSafeAreaInsetsDidChange] };
            self.cover_clock();
        }

        #[unsafe(method(viewDidLayoutSubviews))]
        fn laid_out(&self) {
            let () = unsafe { msg_send![super(self), viewDidLayoutSubviews] };
            self.fit();
        }

        /// The phone is turned. As in Safari the page turns as a picture, and what was in its middle is
        /// there again when its lines are broken anew. Left to itself, WebKit keeps only the number of
        /// points that the page is scrolled down, and those are another place then.
        #[unsafe(method(viewWillTransitionToSize:withTransitionCoordinator:))]
        fn turns(&self, size: CGSize, along: &ProtocolObject<dyn UIViewControllerTransitionCoordinator>) {
            let () = unsafe {
                msg_send![super(self), viewWillTransitionToSize: size, withTransitionCoordinator: along]
            };
            self.ivars().turning.set(true);
            let (web, this) = (self.web().retain(), self.retain());
            type Turn = NonNull<ProtocolObject<dyn UIViewControllerTransitionCoordinatorContext>>;
            let begin = RcBlock::new(move |_: Turn| {
                let turned = web.clone();
                let resize = move || turned.setFrame(CGRect::new(CGPoint::ZERO, size));
                if web.respondsToSelector(sel!(_beginAnimatedResizeWithUpdates:)) {
                    web.begin_turn(&RcBlock::new(resize));
                } else {
                    resize();
                }
            });
            let end = RcBlock::new(move |_: Turn| {
                if this.web().respondsToSelector(sel!(_endAnimatedResize)) {
                    this.web().end_turn();
                }
                this.ivars().turning.set(false);
                this.fit();
                // The page must have settled for that.
                let after = this.clone();
                let show = RcBlock::new(move |_: NonNull<NSTimer>| after.show_field());
                unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.3, false, &show) };
            });
            if !along.animateAlongsideTransition_completion(Some(&begin), Some(&end)) {
                self.ivars().turning.set(false);
            }
        }

        #[unsafe(method(keyboardComes:))]
        fn keyboard_comes(&self, _note: &NSNotification) {
            self.ivars().before_keyboard.set((self.web().scroll_view().contentOffset().y, false));
        }

        /// By now WebKit has scrolled the page to the field. On iOS 27.2 it often puts it back a moment
        /// later, and the field is under the keyboard: a late message from the page's own process, which
        /// does not know yet that the page has moved. Then, and only then, it is asked once more.
        #[unsafe(method(keyboardIsThere:))]
        fn keyboard_is_there(&self, _note: &NSNotification) {
            if self.ivars().before_keyboard.get() == (self.web().scroll_view().contentOffset().y, true) {
                moment("the page was put back, the field is shown again");
                self.show_field();
            }
        }

        /// Asked for a held picture that is not in a link. Apple does not document this one.
        #[unsafe(method(_webView:contextMenuConfigurationForElement:completionHandler:))]
        fn picture_held(
            &self,
            _web: &WebView,
            _element: &AnyObject,
            done: &DynBlock<dyn Fn(*mut UIContextMenuConfiguration)>,
        ) {
            done.call((Retained::as_ptr(&picture_menu(self.mtm())).cast_mut(),));
        }
    }

    unsafe impl WKScriptMessageHandler for WebScreen {
        /// See page.js: a page is ready to be seen, or it wants the phone to be felt.
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn page_says(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            let mtm = self.mtm();
            if &*unsafe { message.name() } == ns_string!("ready") {
                self.hide_wheel();
                return self.open_curtain();
            }
            let body = unsafe { message.body() };
            if body.downcast_ref::<NSNumber>().is_some_and(NSNumber::as_bool) {
                UINotificationFeedbackGenerator::new(mtm)
                    .notificationOccurred(UINotificationFeedbackType::Success);
            } else {
                // What replaces this way to make one needs iOS 17.5.
                #[allow(deprecated)]
                UIImpactFeedbackGenerator::initWithStyle(
                    UIImpactFeedbackGenerator::alloc(mtm),
                    UIImpactFeedbackStyle::Light,
                )
                .impactOccurred();
            }
        }
    }
);

/// Of what WebKit offers for a held picture, only what is about the picture itself. "Share", "Copy" and
/// "Look Up" pass on its address, or that of its link, and with it where the server is.
fn picture_menu(mtm: MainThreadMarker) -> Retained<UIContextMenuConfiguration> {
    let menu = RcBlock::new(move |offered: NonNull<NSArray<UIMenuElement>>| {
        let ours = |it: &Retained<UIMenuElement>| {
            it.downcast_ref::<UIAction>().is_some_and(|action| {
                let name = action.identifier();
                &*name == ns_string!("WKElementActionTypeSaveImage")
                    || &*name == ns_string!("WKElementActionTypeCopySubject")
            })
        };
        let parts: Vec<_> = unsafe { offered.as_ref() }.to_vec().into_iter().filter(ours).collect();
        Retained::autorelease_ptr(UIMenu::menuWithChildren(&NSArray::from_retained_slice(&parts), mtm))
    });
    unsafe {
        UIContextMenuConfiguration::configurationWithIdentifier_previewProvider_actionProvider(
            None,
            ptr::null_mut(),
            RcBlock::as_ptr(&menu),
            mtm,
        )
    }
}

impl WebScreen {
    /// `note`: what `leave_note` gave before iOS ended the app in the background.
    pub fn new(site: Site, note: Option<Retained<Note>>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Inner {
            site,
            web: OnceCell::new(),
            downloads: OnceCell::new(),
            strip: OnceCell::new(),
            before_keyboard: Cell::default(),
            turning: Cell::new(false),
            arrived: Cell::new(false),
            bad: RefCell::default(),
            wanted: RefCell::new(None),
            curtain: RefCell::new(None),
            cover: RefCell::new(None),
            again: RefCell::new(None),
            wheel: RefCell::new(None),
            waiting: RefCell::new(None),
            gave_up: Cell::new(false),
            thrown_away: Cell::new(None),
            stale: Cell::new(false),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let view = this.view().expect("a view controller makes its view");
        view.setBackgroundColor(Some(&BACKGROUND.ui()));

        let web = this.web_view(view.bounds(), mtm);
        view.addSubview(&web);
        let _ = this.ivars().web.set(web);
        let news = NSNotificationCenter::defaultCenter();
        unsafe {
            let (comes, there) = (UIKeyboardWillShowNotification, UIKeyboardDidShowNotification);
            news.addObserver_selector_name_object(&this, sel!(keyboardComes:), Some(comes), None);
            news.addObserver_selector_name_object(&this, sel!(keyboardIsThere:), Some(there), None);
        }
        this.close_curtain();
        let _ = this.ivars().downloads.set(Downloads::new(&this, mtm));

        if !note.is_some_and(|note| this.come_back(&note)) {
            this.first_page();
        }
        this
    }

    /// To the page of the note, if that is one of this server's. WebKit knows the way back from there
    /// too, and how far it was scrolled. If it does not take its part of the note, the address is left.
    fn come_back(&self, note: &Note) -> bool {
        let address = note.objectForKey(ns_string!("address")).and_then(|it| it.downcast::<NSString>().ok());
        let Some(address) = address.filter(|address| self.ivars().site.has(&address.to_string())) else {
            return false;
        };
        if let Some(state) = note.objectForKey(ns_string!("state")) {
            unsafe { self.web().set_state(&state) };
        }
        let taken = self.web().url().is_some();
        moment(if taken { "back to the page, by WebKit" } else { "back to the page, by its address" });
        if !taken && let Some(url) = NSURL::URLWithString(&address) {
            self.load(&url);
        }
        true
    }

    fn web_view(&self, frame: CGRect, mtm: MainThreadMarker) -> Retained<WebView> {
        let configuration = unsafe { WKWebViewConfiguration::new(mtm) };
        // Videos play where they are in the page. The iPhone's default is full screen only.
        let () = unsafe { msg_send![&configuration, setAllowsInlineMediaPlayback: true] };
        let script = NSString::from_str(include_str!("page.js"));
        unsafe {
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                WKUserScript::alloc(mtm),
                &script,
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
            );
            let page = configuration.userContentController();
            page.addUserScript(&script);
            // This holds on to us, as we do to the web view: `change_address` lets go of it.
            page.addScriptMessageHandler_name(ProtocolObject::from_ref(self), ns_string!("haptic"));
            page.addScriptMessageHandler_name(ProtocolObject::from_ref(self), ns_string!("ready"));
        }

        let web = WebView::init(WebView::alloc(mtm), frame, &configuration);
        web.set_navigation_delegate(Some(ProtocolObject::from_ref(self)));
        web.set_ui_delegate(Some(ProtocolObject::from_ref(self)));
        web.set_swipe_back(true);
        // No white frame before the first page is drawn, nor around it.
        let dark = BACKGROUND.ui();
        web.setOpaque(false);
        web.setBackgroundColor(Some(&dark));
        web.set_under_page_background(Some(&dark));
        let scroll = web.scroll_view();
        scroll.setBackgroundColor(Some(&dark));
        // Every page gets the whole screen, and says itself what must stay clear of the clock and the home
        // bar (viewport-fit=cover). Left to WebKit, the first page is laid out too short, as seen on
        // iOS 26.2: it makes room for both and keeps it when the page then says that it needs none.
        scroll.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
        // WebKit makes every page bounce, also one that has nothing to scroll.
        scroll.setAlwaysBounceVertical(false);

        let strip = UIView::new(mtm);
        strip.setBackgroundColor(Some(&dark));
        strip.setUserInteractionEnabled(false);
        strip.setAlpha(0.0);
        scroll.addSubview(&strip);
        let _ = self.ivars().strip.set(strip);
        // WebKit keeps its own besides, and does not hold on to ours.
        unsafe { scroll.setDelegate(Some(ProtocolObject::from_ref(self))) };
        web
    }

    /// Brings the field that somebody writes in, if there is one, into sight above the keyboard: what WebKit
    /// does itself when a field is tapped. Apple does not document it.
    fn show_field(&self) {
        // The bar over the keyboard, with "Done", is there only for a field.
        if self.web().inputAccessoryView().is_none() {
            return;
        }
        for part in self.web().scroll_view().subviews().to_vec() {
            if part.isFirstResponder() && part.respondsToSelector(sel!(_zoomToRevealFocusedElement)) {
                let () = unsafe { msg_send![&part, _zoomToRevealFocusedElement] };
            }
        }
    }

    /// The page is as large as the screen. When the phone is turned, `turns` sees to that.
    fn fit(&self) {
        let (Some(web), Some(view)) = (self.ivars().web.get(), self.view()) else { return };
        if !self.ivars().turning.get() && web.frame() != view.bounds() {
            web.setFrame(view.bounds());
        }
        self.cover_clock();
    }

    /// What of a scrolled page passes behind the clock is covered. At its top the page is seen whole.
    /// The strip lies in what scrolls, not over it: so it leaves with the page when that is swiped away,
    /// and is in the picture that WebKit keeps of the page for the way back.
    fn cover_clock(&self) {
        let (Some(web), Some(strip)) = (self.ivars().web.get(), self.ivars().strip.get()) else { return };
        let Some(view) = self.view() else { return };
        let scroll = web.scroll_view();
        // For a web view that lets the ground through WebKit takes the black scroll bar, on iOS 15 with
        // every page anew. On our ground nobody would see it.
        if scroll.indicatorStyle() != UIScrollViewIndicatorStyle::White {
            scroll.setIndicatorStyle(UIScrollViewIndicatorStyle::White);
        }
        let seen = scroll.bounds(); // begins as far down as the page is scrolled
        strip.setFrame(CGRect::new(seen.origin, CGSize::new(seen.size.width, view.safeAreaInsets().top)));
        strip.setAlpha((seen.origin.y / 12.0).clamp(0.0, 1.0));
    }

    fn web(&self) -> &WebView {
        self.ivars().web.get().expect("made in new")
    }

    fn downloads(&self) -> &Downloads {
        self.ivars().downloads.get().expect("made in new")
    }

    fn is_ours(&self, url: &NSURL) -> bool {
        url.absoluteString().is_some_and(|url| self.ivars().site.has(&url.to_string()))
    }

    // ---- going somewhere ----

    fn first_page(&self) {
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(self.ivars().site.as_str())) {
            self.load(&url);
        }
    }

    fn load(&self, url: &NSURL) {
        moment("a page is asked for");
        self.web().load(&NSURLRequest::requestWithURL(url));
    }

    fn where_to(&self, action: &WKNavigationAction) -> WKNavigationActionPolicy {
        if unsafe { action.shouldPerformDownload() } {
            return WKNavigationActionPolicy::Download; // <a download>
        }
        let request = unsafe { action.request() };
        // Without a frame it is a new window, see `new_window`. What a frame inside a page shows is
        // that page's business.
        if !unsafe { action.targetFrame() }.is_some_and(|frame| unsafe { frame.isMainFrame() }) {
            return WKNavigationActionPolicy::Allow;
        }
        let Some(url) = request.URL() else { return WKNavigationActionPolicy::Cancel };
        if !self.is_ours(&url) {
            self.hide_wheel(); // when it was one of ours that led there
            if self.ivars().arrived.get() {
                self.open_outside(&url);
            } else {
                let to = url.host().unwrap_or_default();
                let text = format!("It sends the app on to {to}. Does this Wi-Fi want you to sign in first?");
                self.cover("arrow.triangle.turn.up.right.circle", "The server leads somewhere else", &text);
            }
            return WKNavigationActionPolicy::Cancel;
        }
        // What was sent with a form is not sent twice: "Try again" then goes back to the page before.
        if request.HTTPMethod().is_some_and(|method| &*method == ns_string!("GET")) {
            self.ivars().wanted.replace(Some(url));
        }
        WKNavigationActionPolicy::Allow
    }

    /// In Safari, or in the app that this kind of address belongs to.
    fn open_outside(&self, url: &NSURL) {
        let app = UIApplication::sharedApplication(self.mtm());
        unsafe { app.openURL_options_completionHandler(url, &NSDictionary::new(), None) };
    }

    fn what_came(&self, answer: &WKNavigationResponse) -> WKNavigationResponsePolicy {
        let main = unsafe { answer.isForMainFrame() };
        let known = unsafe { answer.canShowMIMEType() };
        let answer = unsafe { answer.response() };
        let http = answer.downcast_ref::<NSHTTPURLResponse>();
        let attached = http
            .and_then(|http| http.valueForHTTPHeaderField(ns_string!("Content-Disposition")))
            .is_some_and(|value| value.to_string().to_ascii_lowercase().starts_with("attachment"));
        moment(&format!("an answer: {}", answer.MIMEType().unwrap_or_default()));
        if main && self.ivars().gave_up.get() {
            return WKNavigationResponsePolicy::Cancel;
        }
        if main {
            self.wait_on(); // for the page itself
        }
        if attached || !known {
            return WKNavigationResponsePolicy::Download;
        }
        if !main {
            return WKNavigationResponsePolicy::Allow;
        }
        let status = http.map_or(200, NSHTTPURLResponse::statusCode);
        if matches!(status, 502..=504) {
            // Something in front of the server answered in its place.
            self.cover(
                "wifi.slash",
                "The server is not running",
                "Its address answers, but the server behind it does not.",
            );
            return WKNavigationResponsePolicy::Cancel;
        }
        // A bare picture or video would take the page's place, with no way back in sight. It is
        // offered for saving instead.
        let page = answer.MIMEType().is_some_and(|kind| &*kind == ns_string!("text/html"));
        if page || status >= 400 {
            let address = answer.URL().and_then(|url| url.absoluteString()).unwrap_or_default().to_string();
            let mut bad = self.ivars().bad.borrow_mut();
            if status < 400 {
                bad.remove(&address)
            } else {
                bad.insert(address)
            };
            WKNavigationResponsePolicy::Allow
        } else {
            WKNavigationResponsePolicy::Download
        }
    }

    // ---- when there is no page ----

    /// WebKit itself sets no limit when a link is tapped: the page before would stay for good, with the
    /// wheel on it.
    fn wait(&self) {
        self.stop_waiting();
        self.ivars().gave_up.set(false);
        let this = Weak::new(self);
        let over = RcBlock::new(move |_| {
            if let Some(this) = this.load() {
                this.give_up();
            }
        });
        let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(PATIENCE, false, &over) };
        self.ivars().waiting.replace(Some(timer));
    }

    /// From now on, the full time again.
    fn wait_on(&self) {
        if let Some(timer) = &*self.ivars().waiting.borrow() {
            timer.setFireDate(&NSDate::dateWithTimeIntervalSinceNow(PATIENCE));
        }
    }

    fn stop_waiting(&self) {
        if let Some(timer) = self.ivars().waiting.take() {
            timer.invalidate();
        }
    }

    /// The page is not called off: that would also end what the page before still has going, an upload
    /// for example. It is only not let in when it comes after all (`what_came`).
    fn give_up(&self) {
        self.stop_waiting();
        self.ivars().gave_up.set(true);
        self.hide_wheel();
        let text = format!("It has said nothing for {PATIENCE} seconds.");
        self.cover("wifi.slash", "The server does not answer", &text);
    }

    fn went_wrong(&self, error: &NSError) {
        self.hide_wheel();
        if &*error.domain() != unsafe { NSURLErrorDomain } {
            return self.no_new_page(); // no failure: we said no ourselves, or it became a download
        }
        if error.code() == NSURLErrorCancelled {
            return; // the next page was asked for before this one came
        }
        let why = error.localizedDescription().to_string();
        let code = error.code();
        if code == NSURLErrorNotConnectedToInternet {
            self.cover("wifi.slash", "No internet connection", "Check Wi-Fi or mobile data.");
        } else if (NSURLErrorClientCertificateRequired..=NSURLErrorSecureConnectionFailed).contains(&code) {
            // Its certificate is out of date, for another name, or from nobody the iPhone trusts.
            self.cover("lock.slash", "The connection is not safe", &why);
        } else {
            self.cover("wifi.slash", "The server does not answer", &why);
        }
    }

    /// If we have just said why, that stays. Else the page before is shown again. At the start there is
    /// none.
    fn no_new_page(&self) {
        self.stop_waiting();
        self.hide_wheel();
        let said = self.ivars().again.borrow().as_ref().is_some_and(|again| again.isUserInteractionEnabled());
        if !said && self.ivars().arrived.get() {
            self.uncover();
        } else if !said {
            self.cover("doc", "There is no page at this address", "The server sent something else.");
        }
    }

    fn cover(&self, sign: &str, title: &str, text: &str) {
        moment(title);
        self.uncover();
        let mtm = self.mtm();
        let Some(view) = self.view() else { return };
        let cover = UIView::initWithFrame(UIView::alloc(mtm), view.bounds());
        cover.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
        cover.setBackgroundColor(Some(&BACKGROUND.ui()));

        let sign = UIImage::systemImageNamed(&NSString::from_str(sign));
        let sign = UIImageView::initWithImage(UIImageView::alloc(mtm), sign.as_deref());
        let size = UIImageSymbolConfiguration::configurationWithTextStyle(unsafe { UIFontTextStyleTitle1 });
        sign.setPreferredSymbolConfiguration(Some(&size));
        sign.setContentMode(UIViewContentMode::Center);
        unsafe { sign.setTintColor(Some(&ACCENT.ui())) };
        let (title, text) = (heading(title, mtm), paragraph(text, mtm));
        title.setTextAlignment(NSTextAlignment::Center);
        text.setTextAlignment(NSTextAlignment::Center);

        let this = Weak::new(self);
        let again = button(
            "Try again",
            true,
            move |_| {
                if let Some(this) = this.load() {
                    this.try_again()
                }
            },
            mtm,
        );
        // The page before is still there, with whatever was typed into it. If there is none, maybe
        // the address is wrong.
        let this = Weak::new(self);
        let there = self.ivars().arrived.get();
        let other = move |_: &_| match this.load() {
            Some(this) if there => this.uncover(),
            Some(this) => this.change_address(),
            None => {}
        };
        let other = button(if there { "Go back" } else { "Change server address" }, false, other, mtm);
        self.ivars().again.replace(Some(again.clone()));
        let parts = vec![
            sign.into_super(),
            title.into_super(),
            text.into_super(),
            again.into_super().into_super(),
            other.into_super().into_super(),
        ];
        column(&cover, parts, Place::Middle, mtm);
        view.addSubview(&cover);
        self.ivars().cover.replace(Some(cover));
    }

    fn uncover(&self) {
        self.ivars().again.replace(None);
        if let Some(cover) = self.ivars().cover.take() {
            cover.removeFromSuperview();
        }
    }

    fn try_again(&self) {
        if let Some(again) = &*self.ivars().again.borrow() {
            busy(again, true);
        }
        let wanted = self.ivars().wanted.borrow().clone();
        match wanted {
            Some(url) => self.load(&url),
            None => self.first_page(),
        }
    }

    /// For a page that iOS threw away. If that happened before it had come, there is nothing to
    /// load again, and WebKit then does nothing.
    fn once_more(&self) {
        if self.web().reload().is_none() {
            self.try_again();
        }
    }

    /// Hides the first page until it stands still. The next ones know from the start where they are.
    fn close_curtain(&self) {
        if let Some(old) = self.ivars().curtain.take() {
            old.removeFromSuperview();
        }
        let Some(view) = self.view() else { return };
        let curtain = UIView::initWithFrame(UIView::alloc(self.mtm()), view.bounds());
        curtain.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
        curtain.setBackgroundColor(Some(&BACKGROUND.ui()));
        view.insertSubview_aboveSubview(&curtain, self.web());
        self.ivars().curtain.replace(Some(curtain));
    }

    fn open_curtain(&self) {
        let Some(curtain) = self.ivars().curtain.take() else { return };
        moment("the page is shown");
        let (fading, gone) = (curtain.clone(), curtain);
        UIView::animateWithDuration_animations_completion(
            0.15,
            &RcBlock::new(move || fading.setAlpha(0.0)),
            Some(&RcBlock::new(move |_| gone.removeFromSuperview())),
            self.mtm(),
        );
    }

    /// A small turning wheel, but only when a page takes longer than a second. The page that is
    /// there stays until the next one comes. When that comes only half, the wheel goes on turning.
    fn show_wheel(&self) {
        self.hide_wheel();
        if self.ivars().cover.borrow().is_some() {
            return; // the button shows it
        }
        let mtm = self.mtm();
        let Some(view) = self.view() else { return };
        let wheel = UIActivityIndicatorView::initWithActivityIndicatorStyle(
            UIActivityIndicatorView::alloc(mtm),
            UIActivityIndicatorViewStyle::Large,
        );
        wheel.setCenter(view.center());
        wheel.setAutoresizingMask(
            UIViewAutoresizing::FlexibleLeftMargin
                | UIViewAutoresizing::FlexibleRightMargin
                | UIViewAutoresizing::FlexibleTopMargin
                | UIViewAutoresizing::FlexibleBottomMargin,
        );
        wheel.setAlpha(0.0);
        wheel.setUserInteractionEnabled(false);
        wheel.startAnimating();
        view.addSubview(&wheel);
        let shown = wheel.clone();
        UIView::animateWithDuration_delay_options_animations_completion(
            0.3,
            1.0,
            UIViewAnimationOptions::empty(),
            &RcBlock::new(move || shown.setAlpha(1.0)),
            None,
            mtm,
        );
        self.ivars().wheel.replace(Some(wheel.into_super()));
    }

    fn hide_wheel(&self) {
        if let Some(wheel) = self.ivars().wheel.take() {
            wheel.removeFromSuperview();
        }
    }

    // ---- asked from outside ----

    /// While the app is away, iOS stops it, and the time does not count.
    pub fn went_away(&self) {
        if let Some(timer) = &*self.ivars().waiting.borrow() {
            timer.setFireDate(&NSDate::distantFuture());
        }
    }

    /// The app is in front again.
    pub fn came_back(&self) {
        self.wait_on();
        if self.ivars().stale.take() {
            self.once_more();
        } else if self.ivars().cover.borrow().is_some() {
            self.try_again();
        }
    }

    pub fn change_address(&self) {
        let top = dialog::top(self);
        if &*top != self as &UIViewController {
            return; // something else is open, maybe this very question
        }
        let this = self.retain();
        let done = move |site: Site| {
            address::save(&site);
            let Some(window) = this.view().and_then(|view| view.window()) else { return };
            let page = unsafe { this.web().configuration().userContentController() };
            for name in [ns_string!("haptic"), ns_string!("ready")] {
                unsafe { page.removeScriptMessageHandlerForName(name) };
            }
            // A new screen, so that no swipe goes back to a page of the server before.
            window.setRootViewController(Some(&WebScreen::new(site, None, this.mtm())));
        };
        address::change(self, &self.ivars().site, done, self.mtm());
    }

    /// The page to come back to if iOS ends the app while it is away, and the window it is for.
    pub fn leave_note(&self, window: &NSString) -> Option<Retained<Note>> {
        // Not `url`: that may be a page which has been asked for and is not there yet.
        let there = || unsafe { self.web().way_here().currentItem().map(|page| page.URL()) };
        let wanted = || self.ivars().wanted.borrow().clone();
        let page = if self.ivars().arrived.get() { there() } else { wanted() };
        let address = page?.absoluteString()?;
        if self.ivars().bad.borrow().contains(&address.to_string()) {
            return None;
        }
        let mut names = vec![ns_string!("window"), ns_string!("address")];
        let mut parts: Vec<&AnyObject> = vec![window, &address];
        // WebKit would go on to a page that has not come.
        let busy = self.ivars().waiting.borrow().is_some() || self.ivars().gave_up.get();
        let state = self.web().state().filter(|_| !busy);
        if let Some(state) = &state {
            names.push(ns_string!("state"));
            parts.push(state);
        }
        Some(NSDictionary::from_slices(&names, &parts))
    }
}
