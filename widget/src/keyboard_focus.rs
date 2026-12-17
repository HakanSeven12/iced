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
    /// the focus. With no `color` the ring takes `text_color`, the color of
    /// the widget's own text, so that every style shows the focus and the
    /// ring stands out where the text does. The ring is inside `bounds`, so a
    /// parent that clips its children does not cut it.
    pub(crate) fn draw<Renderer: renderer::Renderer>(
        self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        radius: border::Radius,
        color: Option<Color>,
        text_color: Color,
    ) {
        if !self.is_focused {
            return;
        }
        let color = color.unwrap_or(text_color);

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

#[cfg(test)]
pub(crate) mod testing {
    //! A widget with its tree and layout, and a renderer that records the
    //! quads, to test the keyboard focus of a widget.
    use super::*;
    use crate::Theme;
    use crate::core::image;
    use crate::core::keyboard::{Location, Modifiers};
    use crate::core::layout::{self, Layout, Limits};
    use crate::core::text::{self, Text};
    use crate::core::widget::Tree;
    use crate::core::widget::operation::focusable;
    use crate::core::{Element, Font, Pixels, Point, Shell, Size, Transformation, window};

    /// A renderer that keeps the quads it is given.
    #[derive(Debug, Default)]
    pub(crate) struct Recorder {
        pub(crate) quads: Vec<renderer::Quad>,
    }

    impl renderer::Renderer for Recorder {
        fn start_layer(&mut self, _bounds: Rectangle) {}

        fn end_layer(&mut self) {}

        fn start_transformation(&mut self, _transformation: Transformation) {}

        fn end_transformation(&mut self) {}

        fn fill_quad(&mut self, quad: renderer::Quad, _background: impl Into<Background>) {
            self.quads.push(quad);
        }

        fn allocate_image(
            &mut self,
            handle: &image::Handle,
            callback: impl FnOnce(Result<image::Allocation, image::Error>) + Send + 'static,
        ) {
            ().allocate_image(handle, callback);
        }

        fn hint(&mut self, _scale: renderer::Scale) {}

        fn scale(&self) -> Option<renderer::Scale> {
            None
        }

        fn reset(&mut self, _new_bounds: Rectangle) {}

        fn settings(&self) -> renderer::Settings {
            renderer::Settings::default()
        }
    }

    impl text::Renderer for Recorder {
        type Font = Font;
        type Paragraph = ();
        type Editor = ();

        const ICON_FONT: Font = Font::DEFAULT;
        const CHECKMARK_ICON: char = '0';
        const ARROW_DOWN_ICON: char = '0';
        const SCROLL_UP_ICON: char = '0';
        const SCROLL_DOWN_ICON: char = '0';
        const SCROLL_LEFT_ICON: char = '0';
        const SCROLL_RIGHT_ICON: char = '0';
        const ICED_LOGO: char = '0';

        fn default_font(&self) -> Self::Font {
            Font::default()
        }

        fn default_size(&self) -> Pixels {
            Pixels(16.0)
        }

        fn fill_paragraph(&mut self, _: &(), _: Point, _: Color, _: Rectangle) {}

        fn fill_editor(&mut self, _: &(), _: Point, _: Color, _: Rectangle) {}

        fn fill_text(&mut self, _: Text, _: Point, _: Color, _: Rectangle) {}
    }

    /// The color of the focus ring in the tests.
    pub(crate) const RING: Color = Color::from_rgb(1.0, 0.0, 0.0);

    /// One widget, laid out at the origin.
    pub(crate) struct Harness<'a, Message> {
        element: Element<'a, Message, Theme, Recorder>,
        tree: Tree,
        node: layout::Node,
    }

    impl<'a, Message> Harness<'a, Message> {
        pub(crate) fn new(element: impl Into<Element<'a, Message, Theme, Recorder>>) -> Self {
            let mut element = element.into();
            let mut tree = Tree::new(&element);
            element.as_widget_mut().diff(&mut tree);
            let node = element.as_widget_mut().layout(
                &mut tree,
                &Recorder::default(),
                &Limits::new(Size::ZERO, Size::new(200.0, 40.0)),
            );

            Self {
                element,
                tree,
                node,
            }
        }

        fn run<T>(&mut self, operation: impl Operation<T> + 'static) -> Option<T> {
            let mut operation: Box<dyn Operation<T>> = Box::new(operation);

            loop {
                self.element.as_widget_mut().operate(
                    &mut self.tree,
                    Layout::new(&self.node),
                    &Recorder::default(),
                    &mut operation::black_box(operation.as_mut()),
                );

                match operation.finish() {
                    operation::Outcome::Chain(next) => operation = next,
                    operation::Outcome::Some(output) => return Some(output),
                    operation::Outcome::None => return None,
                }
            }
        }

        /// How many focusable widgets the focus steps see.
        pub(crate) fn focusables(&mut self) -> usize {
            self.run(focusable::count()).map_or(0, |count| count.total)
        }

        /// Whether a widget has the focus.
        pub(crate) fn is_focused(&mut self) -> bool {
            self.run(focusable::count())
                .is_some_and(|count| count.focused.is_some())
        }

        /// Tab: the first focusable widget takes the focus.
        pub(crate) fn focus_next(&mut self) {
            let _ = self.run(focusable::focus_next::<()>());
        }

        /// Gives `event` to the widget, with the cursor at `cursor`, and
        /// returns the messages it published.
        pub(crate) fn send(&mut self, event: Event, cursor: Point) -> Vec<Message> {
            self.deliver(event, cursor, false).0
        }

        /// Gives `event` to the widget after another widget took it, and
        /// returns the messages it published.
        pub(crate) fn send_taken(&mut self, event: Event) -> Vec<Message> {
            self.deliver(event, AWAY, true).0
        }

        /// Gives `event` to the widget, and returns whether it asked to be
        /// drawn again.
        pub(crate) fn redraws_after(&mut self, event: Event) -> bool {
            self.deliver(event, AWAY, false).1
        }

        fn deliver(&mut self, event: Event, cursor: Point, taken: bool) -> (Vec<Message>, bool) {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&window::Headless, Waker::noop(), &mut messages);
            if taken {
                shell.capture_event();
            }

            self.element.as_widget_mut().update(
                &mut self.tree,
                &event,
                Layout::new(&self.node),
                mouse::Cursor::Available(cursor),
                &Recorder::default(),
                &mut shell,
                &Rectangle::with_size(Size::new(200.0, 40.0)),
            );

            let redraw = shell.redraw_request() != window::RedrawRequest::Wait;
            (messages, redraw)
        }

        /// The bounds of the quads drawn in the focus ring's color, with its
        /// width.
        pub(crate) fn rings(&self) -> Vec<Rectangle> {
            self.ring_quads()
                .into_iter()
                .map(|quad| quad.bounds)
                .collect()
        }

        /// The corner radius of the focus ring, if it is drawn.
        pub(crate) fn ring_radius(&self) -> Option<border::Radius> {
            self.ring_quads().first().map(|quad| quad.border.radius)
        }

        /// The colors of the rings drawn while the parent gives
        /// `text_color`: the quads with the ring's width.
        pub(crate) fn ring_colors(&self, text_color: Color) -> Vec<Color> {
            self.quads(text_color)
                .into_iter()
                .filter(|quad| quad.border.width == RING_WIDTH)
                .map(|quad| quad.border.color)
                .collect()
        }

        fn ring_quads(&self) -> Vec<renderer::Quad> {
            self.quads(Color::BLACK)
                .into_iter()
                .filter(|quad| quad.border.color == RING && quad.border.width == RING_WIDTH)
                .collect()
        }

        fn quads(&self, text_color: Color) -> Vec<renderer::Quad> {
            let mut renderer = Recorder::default();

            self.element.as_widget().draw(
                &self.tree,
                &mut renderer,
                &Theme::Light,
                &renderer::Style { text_color },
                Layout::new(&self.node),
                mouse::Cursor::Unavailable,
                &Rectangle::with_size(Size::new(200.0, 40.0)),
            );

            renderer.quads
        }

        /// The bounds of the widget.
        pub(crate) fn bounds(&self) -> Rectangle {
            self.node.bounds()
        }
    }

    /// A press of the named key, not repeated, with `modifiers`.
    pub(crate) fn key(named: key::Named, modifiers: Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    /// A left mouse press.
    pub(crate) fn press() -> Event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
    }

    /// A point outside every widget of the tests.
    pub(crate) const AWAY: Point = Point::new(500.0, 500.0);

    use crate::core::shell::Waker;
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use crate::core::keyboard::Modifiers;

    #[test]
    fn space_and_enter_activate_only_while_focused() {
        let mut focus = Focus::default();
        let space = key(key::Named::Space, Modifiers::empty());
        assert_eq!(focus.update(&space, true), Outcome::None);

        focus.is_focused = true;
        assert_eq!(focus.update(&space, false), Outcome::Activated);
        let enter = key(key::Named::Enter, Modifiers::empty());
        assert_eq!(focus.update(&enter, true), Outcome::Activated);
        assert_eq!(focus.update(&enter, false), Outcome::None);
    }

    #[test]
    fn a_repeated_key_or_a_shortcut_does_not_activate() {
        let mut focus = Focus { is_focused: true };
        let mut repeated = key(key::Named::Space, Modifiers::empty());
        if let Event::Keyboard(keyboard::Event::KeyPressed { repeat, .. }) = &mut repeated {
            *repeat = true;
        }
        assert_eq!(focus.update(&repeated, true), Outcome::None);
        assert_eq!(
            focus.update(&key(key::Named::Enter, Modifiers::COMMAND), true),
            Outcome::None
        );
        assert_eq!(
            focus.update(&key(key::Named::Space, Modifiers::ALT), true),
            Outcome::None
        );
    }

    #[test]
    fn the_focus_operations_set_and_clear_the_focus() {
        use operation::Focusable as _;

        let mut focus = Focus::default();
        focus.focus();
        assert!(focus.is_focused());
        focus.unfocus();
        assert!(!focus.is_focused());
    }

    #[test]
    fn a_press_anywhere_ends_the_focus() {
        let mut focus = Focus { is_focused: true };
        assert_eq!(focus.update(&press(), true), Outcome::Unfocused);
        assert!(!focus.is_focused);
        assert_eq!(focus.update(&press(), true), Outcome::None);
    }
}
