//! Downloads: a file goes to the app's temporary folder, then the system's own sheet offers what
//! can be done with it (save to Photos or Files, send, print).

use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
};

use block2::{DynBlock, RcBlock};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{
    NSArray, NSData, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol, NSProgressReporting, NSString,
    NSTemporaryDirectory, NSURL, NSURLResponse,
};
use objc2_ui_kit::{
    NSDirectionalEdgeInsets, NSLayoutConstraint, UIActivityIndicatorView, UIActivityType,
    UIActivityViewController, UIContentSizeCategoryAccessibilityMedium, UILayoutConstraintAxis,
    UILayoutPriorityRequired, UIProgressView, UIStackView, UIStackViewAlignment, UIView,
    UIViewAnimationOptions,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};

use crate::{
    dialog, moment,
    names::file_name,
    screen::{ACCENT, PANEL, button, paragraph},
    web::WebScreen,
};

struct Running {
    download: Retained<WKDownload>,
    file: Option<PathBuf>,
    /// At the top of the screen, with a way to cancel.
    banner: Retained<UIView>,
    /// In the banner, once the server has said how much is coming.
    progress: Retained<UIProgressView>,
}

pub struct Inner {
    screen: Weak<WebScreen>,
    running: RefCell<Vec<Running>>,
    /// Finished, but not offered yet.
    ready: RefCell<Vec<PathBuf>>,
    offering: Cell<bool>,
    count: Cell<usize>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "Downloads"]
    #[ivars = Inner]
    pub struct Downloads;

    unsafe impl NSObjectProtocol for Downloads {}

    unsafe impl WKDownloadDelegate for Downloads {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn where_to(
            &self,
            download: &WKDownload,
            answer: &NSURLResponse,
            name: &NSString,
            decide: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let status =
                answer.downcast_ref::<NSHTTPURLResponse>().map_or(200, NSHTTPURLResponse::statusCode);
            let file = if status < 400 { self.place_for(&name.to_string()) } else { None };
            let Some(file) = file else {
                self.done_with(download);
                decide.call((std::ptr::null_mut(),)); // which cancels it
                return self.sorry(&format!("The server answered with error {status}."));
            };
            let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
            for running in self.ivars().running.borrow_mut().iter_mut().filter(|r| &*r.download == download) {
                running.file = Some(file.clone());
                running.progress.setHidden(answer.expectedContentLength() <= 0);
            }
            decide.call((Retained::as_ptr(&url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn finished(&self, download: &WKDownload) {
            if let Some(file) = self.done_with(download).and_then(|running| running.file) {
                self.ivars().ready.borrow_mut().push(file);
                self.offer();
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn failed(&self, download: &WKDownload, error: &NSError, _rest: Option<&NSData>) {
            // One that was cancelled is not in the list any more, and nobody needs to hear of it.
            if self.done_with(download).is_some() {
                self.sorry(&error.localizedDescription().to_string());
            }
        }
    }
);

fn folder() -> PathBuf {
    PathBuf::from(NSTemporaryDirectory().to_string()).join("downloads")
}

impl Downloads {
    pub fn new(screen: &Retained<WebScreen>, mtm: MainThreadMarker) -> Retained<Self> {
        let _ = fs::remove_dir_all(folder()); // left over if iOS ended the app
        let this = Self::alloc(mtm).set_ivars(Inner {
            screen: Weak::from_retained(screen),
            running: RefCell::default(),
            ready: RefCell::default(),
            offering: Cell::new(false),
            count: Cell::new(0),
        });
        unsafe { msg_send![super(this), init] }
    }

    pub fn take(&self, download: &WKDownload) {
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        let Some(screen) = self.ivars().screen.load() else { return };
        let Some(view) = screen.view() else { return };
        let (banner, progress) = self.banner(download, &view);
        let running = Running { download: download.retain(), file: None, banner, progress };
        self.ivars().running.borrow_mut().push(running);
    }

    /// Each file gets a folder of its own, so that it can keep its name.
    fn place_for(&self, name: &str) -> Option<PathBuf> {
        let count = self.ivars().count.get() + 1;
        self.ivars().count.set(count);
        let folder = folder().join(count.to_string());
        fs::create_dir_all(&folder).ok()?;
        Some(folder.join(file_name(name)))
    }

    fn done_with(&self, download: &WKDownload) -> Option<Running> {
        let mut all = self.ivars().running.borrow_mut();
        let at = all.iter().position(|running| &*running.download == download)?;
        let running = all.remove(at);
        running.banner.removeFromSuperview();
        Some(running)
    }

    fn sorry(&self, why: &str) {
        if let Some(screen) = self.ivars().screen.load() {
            dialog::tell(&screen, "The download did not finish", why, self.mtm());
        }
    }

    /// Opens the sheet for everything that is ready. While one is open the next waits.
    fn offer(&self) {
        let Some(screen) = self.ivars().screen.load() else { return };
        if self.ivars().offering.get() || self.ivars().ready.borrow().is_empty() {
            return;
        }
        let files = self.ivars().ready.take();
        let urls: Vec<_> = files
            .iter()
            .map(|file| NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy())))
            .collect();
        let sheet = unsafe {
            UIActivityViewController::initWithActivityItems_applicationActivities(
                UIActivityViewController::alloc(self.mtm()),
                NSArray::from_retained_slice(&urls).cast_unchecked(),
                None,
            )
        };
        self.ivars().offering.set(true);
        moment(&format!(
            "offers {}",
            urls.iter()
                .filter_map(|url| url.lastPathComponent())
                .map(|it| it.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        let this = self.retain();
        let closed = RcBlock::new(
            move |_kind: *mut UIActivityType, _done: Bool, _items: *mut NSArray, _error: *mut NSError| {
                for file in &files {
                    let _ = fs::remove_file(file);
                }
                moment("the sheet is gone");
                this.ivars().offering.set(false);
                this.offer();
            },
        );
        unsafe { sheet.setCompletionWithItemsHandler(RcBlock::as_ptr(&closed)) };
        dialog::top(&screen).presentViewController_animated_completion(&sheet, true, None);
    }

    /// Comes after half a second: most files are there before that.
    fn banner(&self, download: &WKDownload, view: &UIView) -> (Retained<UIView>, Retained<UIProgressView>) {
        let mtm = self.mtm();
        let wheel = UIActivityIndicatorView::new(mtm);
        wheel.startAnimating();
        let progress = UIProgressView::new(mtm);
        progress.setObservedProgress(Some(&download.progress()));
        progress.setProgressTintColor(Some(&ACCENT.ui()));
        progress.setHidden(true);
        let words = [paragraph("Downloading", mtm).into_super(), progress.clone().into_super()];
        let words = stack(&words, UILayoutConstraintAxis::Vertical, mtm);

        let (this, which) = (Weak::new(self), Weak::new(download));
        let cancel = move |_: &_| {
            if let (Some(this), Some(which)) = (this.load(), which.load()) {
                this.done_with(&which);
                unsafe { which.cancel(None) };
            }
        };
        let cancel = button("Cancel", false, cancel, mtm);
        // The words take the room that is left.
        cancel
            .setContentHuggingPriority_forAxis(UILayoutPriorityRequired, UILayoutConstraintAxis::Horizontal);
        wheel.setContentHuggingPriority_forAxis(UILayoutPriorityRequired, UILayoutConstraintAxis::Horizontal);

        let row = [wheel.into_super(), words.into_super(), cancel.into_super().into_super()];
        let row = stack(&row, UILayoutConstraintAxis::Horizontal, mtm);
        row.setAlignment(UIStackViewAlignment::Center);
        row.setLayoutMarginsRelativeArrangement(true);
        row.setDirectionalLayoutMargins(NSDirectionalEdgeInsets {
            top: 10.0,
            leading: 16.0,
            bottom: 10.0,
            trailing: 10.0,
        });
        row.setBackgroundColor(Some(&PANEL.ui()));
        row.setMaximumContentSizeCategory(Some(unsafe { UIContentSizeCategoryAccessibilityMedium }));
        let () = unsafe {
            let layer: Retained<NSObject> = msg_send![&row, layer];
            msg_send![&layer, setCornerRadius: 18.0f64]
        };
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.addSubview(&row);
        let safe = view.safeAreaLayoutGuide();
        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                row.leadingAnchor().constraintEqualToAnchor_constant(&safe.leadingAnchor(), 12.0),
                row.trailingAnchor().constraintEqualToAnchor_constant(&safe.trailingAnchor(), -12.0),
                row.topAnchor().constraintEqualToAnchor_constant(&safe.topAnchor(), 8.0),
            ]),
            mtm,
        );
        row.setAlpha(0.0);
        let shown = row.clone();
        UIView::animateWithDuration_delay_options_animations_completion(
            0.2,
            0.5,
            UIViewAnimationOptions::AllowUserInteraction,
            &RcBlock::new(move || shown.setAlpha(1.0)),
            None,
            mtm,
        );
        (row.into_super(), progress)
    }
}

fn stack(
    parts: &[Retained<UIView>],
    along: UILayoutConstraintAxis,
    mtm: MainThreadMarker,
) -> Retained<UIStackView> {
    let stack =
        UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::from_retained_slice(parts));
    stack.setAxis(along);
    stack.setSpacing(10.0);
    stack
}
