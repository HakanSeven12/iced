//! The keyboard focus of the widgets that a click uses: [`Button`],
//! [`Checkbox`], [`Radio`] and [`Toggler`].
//!
//! Such a widget takes part in `focus_next` and `focus_previous`. While it
//! has the focus, Space (and Enter, for a button) does what a click does,
//! and the widget draws the focus ring of its style. A mouse press or a
//! touch anywhere takes the focus away, so the ring shows only while the
//! keyboard is in use.
//!
//! [`Button`]: crate::Button
//! [`Checkbox`]: crate::Checkbox
//! [`Radio`]: crate::Radio
//! [`Toggler`]: crate::Toggler
use crate::core::border;
use crate::core::keyboard::{self, key};
use crate::core::mouse;
use crate::core::renderer;
use crate::core::touch;
use crate::core::widget::operation::{self, Operation};
use crate::core::{Background, Border, Color, Event, Rectangle};

/// The width of the focus ring.
pub(crate) const RING_WIDTH: f32 = 2.0;

/// What an event did to a focused widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Nothing.
    None,
    /// The focus went away; draw the widget again.
    Unfocused,
    /// A key did what a click does.
    Activated,
}

/// The keyboard focus of one widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Focus {
    is_focused: bool,
}

impl Focus {
    /// Shows the widget to `operation` as focusable. A widget that cannot be
    /// used is no stop for the focus steps, but while it has the focus it
    /// stays focusable, so that `unfocus` and the next step still clear it.
    pub(crate) fn operate(
        &mut self,
        enabled: bool,
        bounds: Rectangle,
        operation: &mut dyn Operation,
    ) {
        if enabled || self.is_focused {
            operation.focusable(None, bounds, self);
        }
    }

    /// Handles the events that end the focus or use it. Space does what a
    /// click does, and so does Enter when `enter_activates`.
    pub(crate) fn update(&mut self, event: &Event, enter_activates: bool) -> Outcome {
        if !self.is_focused {
            return Outcome::None;
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                self.is_focused = false;
                Outcome::Unfocused
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(named),
                modifiers,
                repeat: false,
                ..
            }) if !modifiers.command()
                && !modifiers.alt()
                && (*named == key::Named::Space
                    || (*named == key::Named::Enter && enter_activates)) =>
            {
                Outcome::Activated
            }
            _ => Outcome::None,
        }
    }

    /// Draws the focus ring over `bounds` in `color`, while the widget has
    /// the focus. The ring is inside `bounds`, so a parent that clips its
    /// children does not cut it.
    pub(crate) fn draw<Renderer: renderer::Renderer>(
        self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        radius: border::Radius,
        color: Option<Color>,
    ) {
        let Some(color) = color.filter(|_| self.is_focused) else {
            return;
        };

        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color,
                    width: RING_WIDTH,
                    radius,
                },
                ..renderer::Quad::default()
            },
            Background::Color(Color::TRANSPARENT),
        );
    }
}

impl operation::Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.is_focused
    }

    fn focus(&mut self) {
        self.is_focused = true;
    }

    fn unfocus(&mut self) {
        self.is_focused = false;
    }
}
