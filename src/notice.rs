//! A plain screen: a title, a text that can be selected, and buttons under it.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_foundation::{NSArray, NSString};
use objc2_ui_kit::{
    NSLayoutConstraint, UIAction, UIButton, UIButtonConfiguration, UIButtonConfigurationSize,
    UIContentSizeCategoryAdjusting, UIEdgeInsets, UIFont, UIFontTextStyleBody, UIFontTextStyleTitle2,
    UILabel, UILayoutConstraintAxis, UIStackView, UITextView, UIView,
};

use crate::screen::{ACCENT, ON_ACCENT, PANEL, Screen, TEXT};

/// A button: what is on it, and what a tap does. The closure is given the button.
pub type Button<'a> = (&'a str, Box<dyn Fn(&UIButton)>);

/// The last button is the main one.
pub fn screen(title: &str, text: &str, buttons: Vec<Button>, mtm: MainThreadMarker) -> Retained<Screen> {
    let (screen, view) = Screen::new(mtm);

    let heading = UILabel::new(mtm);
    heading.setText(Some(&NSString::from_str(title)));
    heading.setNumberOfLines(0);
    heading.setAdjustsFontForContentSizeCategory(true);
    unsafe {
        heading.setFont(Some(&UIFont::preferredFontForTextStyle(UIFontTextStyleTitle2)));
        heading.setTextColor(Some(&TEXT.ui()));
    }

    let body = UITextView::new(mtm);
    body.setText(Some(&NSString::from_str(text)));
    body.setEditable(false);
    body.setAdjustsFontForContentSizeCategory(true);
    body.setFont(Some(&UIFont::preferredFontForTextStyle(unsafe { UIFontTextStyleBody })));
    body.setTextColor(Some(&TEXT.ui()));
    body.setBackgroundColor(Some(&PANEL.ui()));
    body.setTextContainerInset(UIEdgeInsets { top: 16.0, left: 12.0, bottom: 16.0, right: 12.0 });

    let mut parts: Vec<Retained<UIView>> = vec![heading.into_super(), body.into_super().into_super()];
    let last = buttons.len().saturating_sub(1);
    for (i, (label, tap)) in buttons.into_iter().enumerate() {
        parts.push(button(label, i == last, tap, mtm).into_super().into_super());
    }

    let stack =
        UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::from_retained_slice(&parts));
    stack.setAxis(UILayoutConstraintAxis::Vertical);
    stack.setSpacing(16.0);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.addSubview(&stack);
    let safe = view.safeAreaLayoutGuide();
    NSLayoutConstraint::activateConstraints(
        &NSArray::from_retained_slice(&[
            stack.leadingAnchor().constraintEqualToAnchor_constant(&safe.leadingAnchor(), 20.0),
            stack.trailingAnchor().constraintEqualToAnchor_constant(&safe.trailingAnchor(), -20.0),
            stack.topAnchor().constraintEqualToAnchor_constant(&safe.topAnchor(), 24.0),
            stack.bottomAnchor().constraintEqualToAnchor_constant(&safe.bottomAnchor(), -16.0),
        ]),
        mtm,
    );
    screen
}

fn button(label: &str, main: bool, tap: Box<dyn Fn(&UIButton)>, mtm: MainThreadMarker) -> Retained<UIButton> {
    let look = if main {
        let look = UIButtonConfiguration::filledButtonConfiguration(mtm);
        look.setBaseBackgroundColor(Some(&ACCENT.ui()));
        look.setBaseForegroundColor(Some(&ON_ACCENT.ui()));
        look
    } else {
        let look = UIButtonConfiguration::grayButtonConfiguration(mtm);
        look.setBaseForegroundColor(Some(&TEXT.ui()));
        look
    };
    look.setTitle(Some(&NSString::from_str(label)));
    look.setButtonSize(UIButtonConfigurationSize::Large);

    let tap = RcBlock::new(move |action: NonNull<UIAction>| {
        // A tap may replace the screen this button is on. Holding the action keeps this closure
        // alive until it is done.
        let Some(action) = (unsafe { Retained::retain(action.as_ptr()) }) else { return };
        if let Some(button) = action.sender().and_then(|s| s.downcast::<UIButton>().ok()) {
            tap(&button);
        }
    });
    let action = unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&tap), mtm) };
    UIButton::buttonWithConfiguration_primaryAction(&look, Some(&action))
}

/// Changes what is written on a button.
pub fn relabel(button: &UIButton, label: &str) {
    if let Some(look) = button.configuration() {
        look.setTitle(Some(&NSString::from_str(label)));
        button.setConfiguration(Some(&look));
    }
}
