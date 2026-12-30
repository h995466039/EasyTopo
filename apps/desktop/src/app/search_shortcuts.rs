use iced::advanced::{
    layout, mouse, overlay, renderer,
    widget::{self, tree},
    Clipboard, Shell, Widget,
};
use iced::{keyboard, touch, window, Element, Event, Length, Rectangle, Size, Theme, Vector};

use super::Message;

#[derive(Debug)]
pub(super) enum SearchFocusedAction {
    Suppress,
    Publish(Message),
}

pub(super) fn search_focused_action(event: &keyboard::Event) -> Option<SearchFocusedAction> {
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };

    if matches!(
        key.as_ref(),
        keyboard::Key::Named(keyboard::key::Named::Escape)
    ) {
        return Some(if *repeat {
            SearchFocusedAction::Suppress
        } else {
            SearchFocusedAction::Publish(Message::SearchDismiss)
        });
    }

    if !modifiers.command() {
        return None;
    }

    let character = key.to_latin(*physical_key)?.to_ascii_lowercase();
    match character {
        's' | 'o' | 'f' => Some(if *repeat {
            SearchFocusedAction::Suppress
        } else {
            SearchFocusedAction::Publish(search_shortcut_message_for_character(character)?)
        }),
        'z' => Some(SearchFocusedAction::Suppress),
        _ => None,
    }
}

pub(super) fn suppresses_repeat_command(event: &keyboard::Event) -> bool {
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return false;
    };
    if !*repeat || !modifiers.command() {
        return false;
    }
    matches!(
        key.to_latin(*physical_key)
            .map(|character| character.to_ascii_lowercase()),
        Some('s' | 'o' | 'f')
    )
}

#[cfg(test)]
pub(super) fn search_shortcut_message(
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
) -> Option<Message> {
    if !modifiers.command() {
        return None;
    }
    let character = key.to_latin(physical_key)?.to_ascii_lowercase();
    search_shortcut_message_for_character(character)
}

fn search_shortcut_message_for_character(character: char) -> Option<Message> {
    match character {
        's' => Some(Message::SaveLayout),
        'o' => Some(Message::OpenFile),
        'f' => Some(Message::SearchFocus),
        _ => None,
    }
}

pub(super) struct SearchInputGuard<'a> {
    content: Element<'a, Message>,
}

impl<'a> SearchInputGuard<'a> {
    pub(super) fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

impl Widget<Message, Theme, iced::Renderer> for SearchInputGuard<'_> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<tree::Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut tree::Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut tree::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut tree::Tree,
        layout: layout::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut tree::Tree,
        event: &Event,
        layout: layout::Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Keyboard(keyboard_event) = event {
            if let Some(action) = search_focused_action(keyboard_event) {
                match action {
                    SearchFocusedAction::Suppress => {}
                    SearchFocusedAction::Publish(message) => shell.publish(message),
                }
                shell.capture_event();
                return;
            }
        }

        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &tree::Tree,
        layout: layout::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &tree::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: layout::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut tree::Tree,
        layout: layout::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a> From<SearchInputGuard<'a>> for Element<'a, Message> {
    fn from(guard: SearchInputGuard<'a>) -> Self {
        Self::new(guard)
    }
}

pub(super) struct PointerRegion<'a> {
    content: Element<'a, Message>,
    message: Option<Message>,
    unhandled_message: Option<Message>,
}

#[derive(Debug, Default)]
struct PointerRegionState {
    mouse_pressed: Option<mouse::Button>,
    touch_pressed: Option<touch::Finger>,
}

impl PointerRegionState {
    fn clear(&mut self) {
        self.mouse_pressed = None;
        self.touch_pressed = None;
    }

    fn has_active_press(&self) -> bool {
        self.mouse_pressed.is_some() || self.touch_pressed.is_some()
    }
}

impl<'a> PointerRegion<'a> {
    pub(super) fn new(content: impl Into<Element<'a, Message>>, message: Message) -> Self {
        Self {
            content: content.into(),
            message: Some(message),
            unhandled_message: None,
        }
    }

    pub(super) fn blocking(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            message: None,
            unhandled_message: None,
        }
    }

    /// Uses `message` when a left or touch press is not claimed by the content.
    pub(super) fn with_unhandled_message(mut self, message: Message) -> Self {
        self.unhandled_message = Some(message);
        self
    }
}

impl Widget<Message, Theme, iced::Renderer> for PointerRegion<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PointerRegionState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(PointerRegionState::default())
    }

    fn children(&self) -> Vec<tree::Tree> {
        vec![tree::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut tree::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut tree::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut tree::Tree,
        layout: layout::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut tree::Tree,
        event: &Event,
        layout: layout::Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let was_captured = shell.is_event_captured();
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let content_captured = !was_captured && shell.is_event_captured();

        let state = tree.state.downcast_mut::<PointerRegionState>();

        // Stack stops dispatching once an event is captured. Only consume a
        // release owned by this region so a gesture that started on the canvas
        // can still finish over a floating control or overlay.
        match event {
            Event::Window(window::Event::Unfocused) => {
                state.clear();
                return;
            }
            Event::Mouse(mouse::Event::ButtonReleased(button))
                if state.mouse_pressed == Some(*button) =>
            {
                state.mouse_pressed = None;
                shell.capture_event();
                return;
            }
            Event::Touch(touch::Event::FingerLifted { id, .. })
                if state.touch_pressed == Some(*id) =>
            {
                state.touch_pressed = None;
                shell.capture_event();
                return;
            }
            Event::Touch(touch::Event::FingerLost { id, .. })
                if state.touch_pressed == Some(*id) =>
            {
                state.touch_pressed = None;
                shell.capture_event();
                return;
            }
            _ => {}
        }

        if state.has_active_press()
            && matches!(
                event,
                Event::Mouse(mouse::Event::CursorMoved { .. })
                    | Event::Mouse(mouse::Event::CursorLeft)
                    | Event::Mouse(mouse::Event::WheelScrolled { .. })
                    | Event::Touch(touch::Event::FingerMoved { .. })
            )
        {
            shell.capture_event();
            return;
        }

        if !cursor.is_over(layout.bounds()) {
            return;
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                state.mouse_pressed = Some(*button);
                // A left press outside text_input clears its focus without
                // capturing, so the surrounding field can explicitly restore it.
                let message = if *button == mouse::Button::Left && !content_captured {
                    self.unhandled_message.as_ref().or(self.message.as_ref())
                } else {
                    self.message.as_ref()
                };
                if let Some(message) = message {
                    shell.publish(message.clone());
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { .. }) => {
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerPressed { id, .. }) => {
                state.touch_pressed = Some(*id);
                let message = if content_captured {
                    self.message.as_ref()
                } else {
                    self.unhandled_message.as_ref().or(self.message.as_ref())
                };
                if let Some(message) = message {
                    shell.publish(message.clone());
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &tree::Tree,
        layout: layout::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &tree::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: layout::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut tree::Tree,
        layout: layout::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<PointerRegion<'a>> for Element<'a, Message> {
    fn from(region: PointerRegion<'a>) -> Self {
        Self::new(region)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        search_focused_action, suppresses_repeat_command, PointerRegion, SearchFocusedAction,
        SearchInputGuard,
    };
    use crate::app::workbench::{PointerRegionKind, SEARCH_INPUT_ID};
    use crate::app::Message;
    use crate::ui;
    use iced::advanced::{
        clipboard, input_method, layout, mouse, renderer, widget::tree, Clipboard, Shell,
    };
    use iced::widget::{button, container, stack, text, text_input, Column};
    use iced::{keyboard, Element, Event, Length, Point, Rectangle, Size};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct MemoryClipboard {
        standard: Option<String>,
    }

    impl Clipboard for MemoryClipboard {
        fn read(&self, kind: clipboard::Kind) -> Option<String> {
            (kind == clipboard::Kind::Standard)
                .then(|| self.standard.clone())
                .flatten()
        }

        fn write(&mut self, kind: clipboard::Kind, contents: String) {
            if kind == clipboard::Kind::Standard {
                self.standard = Some(contents);
            }
        }
    }

    struct SearchInputHarness<'a> {
        element: Element<'a, Message>,
        tree: tree::Tree,
        node: layout::Node,
        renderer: iced::Renderer,
        clipboard: MemoryClipboard,
        bounds: Rectangle,
    }

    struct SearchSurfaceHarness<'a> {
        element: Element<'a, Message>,
        tree: tree::Tree,
        node: layout::Node,
        renderer: iced::Renderer,
        clipboard: MemoryClipboard,
        bounds: Rectangle,
        input_point: Point,
        title_point: Point,
        page_point: Point,
        outside_point: Point,
    }

    impl<'a> SearchInputHarness<'a> {
        fn new(query: &'a str) -> Self {
            let input = text_input("搜索", query)
                .on_input(Message::SearchChanged)
                .on_submit(Message::SearchSubmit)
                .padding([0, 4])
                .size(13)
                .width(Length::Fill);
            let mut element: Element<'a, Message> = SearchInputGuard::new(input).into();
            let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&element);
            let node = element.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(240.0, 36.0)),
            );
            let bounds = Rectangle::with_size(node.size());
            Self {
                element,
                tree,
                node,
                renderer,
                clipboard: MemoryClipboard::default(),
                bounds,
            }
        }

        fn send(&mut self, event: &Event) -> (Vec<Message>, iced::event::Status) {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            self.element.as_widget_mut().update(
                &mut self.tree,
                event,
                layout::Layout::new(&self.node),
                mouse::Cursor::Available(Point::new(12.0, self.bounds.height / 2.0)),
                &self.renderer,
                &mut self.clipboard,
                &mut shell,
                &self.bounds,
            );
            let status = shell.event_status();
            drop(shell);
            (messages, status)
        }

        fn focus(&mut self) {
            let (messages, status) = self.send(&Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            )));
            assert!(messages.is_empty());
            assert_eq!(status, iced::event::Status::Captured);
        }

        fn rerender(&mut self, query: &'a str) {
            let input = text_input("搜索", query)
                .on_input(Message::SearchChanged)
                .on_submit(Message::SearchSubmit)
                .padding([0, 4])
                .size(13)
                .width(Length::Fill);
            self.element = SearchInputGuard::new(input).into();
            self.element.as_widget_mut().diff(&mut self.tree);
            self.node = self.element.as_widget_mut().layout(
                &mut self.tree,
                &self.renderer,
                &layout::Limits::new(Size::ZERO, Size::new(240.0, 36.0)),
            );
            self.bounds = Rectangle::with_size(self.node.size());
        }

        fn set_modifiers(&mut self, modifiers: keyboard::Modifiers) {
            let (messages, status) = self.send(&Event::Keyboard(
                keyboard::Event::ModifiersChanged(modifiers),
            ));
            assert!(messages.is_empty());
            assert_eq!(status, iced::event::Status::Ignored);
        }

        fn send_key(
            &mut self,
            character: &str,
            code: keyboard::key::Code,
            modifiers: keyboard::Modifiers,
            text: Option<&str>,
            repeat: bool,
        ) -> (Vec<Message>, iced::event::Status) {
            self.set_modifiers(modifiers);
            let key = keyboard::Key::Character(character.into());
            let modified_key = if modifiers.shift() && character.len() == 1 {
                keyboard::Key::Character(character.to_ascii_uppercase().into())
            } else {
                key.clone()
            };
            self.send(&Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modified_key,
                physical_key: keyboard::key::Physical::Code(code),
                location: keyboard::Location::Standard,
                modifiers,
                text: text.map(Into::into),
                repeat,
            }))
        }

        fn clipboard(&self) -> Option<&str> {
            self.clipboard.standard.as_deref()
        }
    }

    impl<'a> SearchSurfaceHarness<'a> {
        fn new(query: &'a str) -> Self {
            let input = text_input("搜索", query)
                .id(SEARCH_INPUT_ID)
                .on_input(Message::SearchChanged)
                .on_submit(Message::SearchSubmit)
                .size(13)
                .width(Length::Fill);
            let field = PointerRegion::new(
                container(SearchInputGuard::new(input))
                    .padding([0, 12])
                    .height(Length::Fixed(36.0))
                    .width(Length::Fixed(240.0)),
                Message::KeepPointerRegion(PointerRegionKind::SearchInput),
            )
            .with_unhandled_message(Message::KeepPointerRegion(PointerRegionKind::Search));
            let dropdown = PointerRegion::new(
                Column::with_children(vec![
                    container(text("搜索结果"))
                        .width(Length::Fill)
                        .height(Length::Fixed(32.0))
                        .into(),
                    button(text("下一页"))
                        .on_press(Message::SearchPage(1))
                        .width(Length::Fill)
                        .height(Length::Fixed(28.0))
                        .into(),
                ])
                .height(Length::Fixed(60.0))
                .width(Length::Fixed(240.0)),
                Message::KeepPointerRegion(PointerRegionKind::Search),
            );
            let outside = container(text("画布"))
                .padding(12)
                .height(Length::Fixed(40.0))
                .width(Length::Fixed(240.0));
            let content =
                Column::with_children(vec![field.into(), dropdown.into(), outside.into()]);
            let mut element: Element<'a, Message> = PointerRegion::new(
                content.width(Length::Fixed(240.0)),
                Message::WorkbenchPointerPressed,
            )
            .into();
            let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&element);
            let node = element.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(240.0, 200.0)),
            );
            let bounds = Rectangle::with_size(node.size());
            let sections = node.children();
            let input_bounds = sections[0].children()[0].bounds();
            let dropdown_origin = sections[1].bounds().position();
            let title_bounds = sections[1].children()[0].bounds();
            let page_bounds = sections[1].children()[1].bounds();
            let input_point = input_bounds.center();
            let title_point = Point::new(
                dropdown_origin.x + title_bounds.center().x,
                dropdown_origin.y + title_bounds.center().y,
            );
            let page_point = Point::new(
                dropdown_origin.x + page_bounds.center().x,
                dropdown_origin.y + page_bounds.center().y,
            );
            let outside_point = sections[2].bounds().center();
            Self {
                element,
                tree,
                node,
                renderer,
                clipboard: MemoryClipboard::default(),
                bounds,
                input_point,
                title_point,
                page_point,
                outside_point,
            }
        }

        fn send_at(&mut self, point: Point, event: &Event) -> (Vec<Message>, iced::event::Status) {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            self.element.as_widget_mut().update(
                &mut self.tree,
                event,
                layout::Layout::new(&self.node),
                mouse::Cursor::Available(point),
                &self.renderer,
                &mut self.clipboard,
                &mut shell,
                &self.bounds,
            );
            let status = shell.event_status();
            drop(shell);
            (messages, status)
        }

        fn click(&mut self, point: Point) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                point,
                &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            )
        }

        fn release(&mut self, point: Point) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                point,
                &Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            )
        }

        fn focus_search(&mut self) {
            let mut operation = iced::advanced::widget::operation::focusable::focus(
                iced::widget::Id::new(SEARCH_INPUT_ID),
            );
            self.element.as_widget_mut().operate(
                &mut self.tree,
                layout::Layout::new(&self.node),
                &self.renderer,
                &mut operation,
            );
        }

        fn type_text(&mut self, character: &str) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                self.input_point,
                &Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Character(character.into()),
                    modified_key: keyboard::Key::Character(character.into()),
                    physical_key: keyboard::key::Physical::Unidentified(
                        keyboard::key::NativeCode::Unidentified,
                    ),
                    location: keyboard::Location::Standard,
                    modifiers: keyboard::Modifiers::empty(),
                    text: Some(character.into()),
                    repeat: false,
                }),
            )
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ProbeEvent {
        MousePressed(mouse::Button),
        MouseReleased(mouse::Button),
        Wheel,
    }

    struct PointerProbe {
        events: Rc<RefCell<Vec<ProbeEvent>>>,
    }

    impl iced::advanced::Widget<Message, iced::Theme, iced::Renderer> for PointerProbe {
        fn size(&self) -> Size<Length> {
            Size::new(Length::Fill, Length::Fill)
        }

        fn layout(
            &mut self,
            _tree: &mut tree::Tree,
            _renderer: &iced::Renderer,
            limits: &layout::Limits,
        ) -> layout::Node {
            layout::atomic(limits, Length::Fill, Length::Fill)
        }

        fn draw(
            &self,
            _tree: &tree::Tree,
            _renderer: &mut iced::Renderer,
            _theme: &iced::Theme,
            _style: &renderer::Style,
            _layout: layout::Layout<'_>,
            _cursor: mouse::Cursor,
            _viewport: &Rectangle,
        ) {
        }

        fn update(
            &mut self,
            _tree: &mut tree::Tree,
            event: &Event,
            layout: layout::Layout<'_>,
            cursor: mouse::Cursor,
            _renderer: &iced::Renderer,
            _clipboard: &mut dyn Clipboard,
            _shell: &mut Shell<'_, Message>,
            _viewport: &Rectangle,
        ) {
            // CanvasProgram handles matching releases even when Stack
            // levitates the cursor over an interactive layer.
            if let Event::Mouse(mouse::Event::ButtonReleased(button)) = event {
                self.events
                    .borrow_mut()
                    .push(ProbeEvent::MouseReleased(*button));
                return;
            }
            if !cursor.is_over(layout.bounds()) {
                return;
            }
            let event = match event {
                Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                    Some(ProbeEvent::MousePressed(*button))
                }
                Event::Mouse(mouse::Event::WheelScrolled { .. }) => Some(ProbeEvent::Wheel),
                _ => None,
            };
            if let Some(event) = event {
                self.events.borrow_mut().push(event);
            }
        }
    }

    struct PointerStackHarness {
        element: Element<'static, Message>,
        tree: tree::Tree,
        node: layout::Node,
        renderer: iced::Renderer,
        clipboard: MemoryClipboard,
        bounds: Rectangle,
        probe_events: Rc<RefCell<Vec<ProbeEvent>>>,
        overlay_point: Point,
        base_point: Point,
    }

    impl PointerStackHarness {
        fn new(overlay_message: Option<Message>) -> Self {
            let probe_events = Rc::new(RefCell::new(Vec::new()));
            let base: Element<'static, Message> = Element::new(PointerProbe {
                events: Rc::clone(&probe_events),
            });
            let control = button(container(text("按钮")))
                .on_press(Message::SearchPage(7))
                .width(Length::Fill)
                .height(Length::Fill);
            let overlay_content = container(control)
                .width(Length::Fixed(80.0))
                .height(Length::Fixed(40.0));
            let overlay: Element<'static, Message> = match overlay_message {
                Some(message) => PointerRegion::new(overlay_content, message).into(),
                None => PointerRegion::blocking(overlay_content).into(),
            };
            let mut element: Element<'static, Message> = stack(vec![base, overlay])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
            let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&element);
            let node = element.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(200.0, 120.0)),
            );
            let bounds = Rectangle::with_size(node.size());
            let overlay_point = node.children()[1].bounds().center();
            let base_point = Point::new(bounds.width - 12.0, bounds.height - 12.0);
            Self {
                element,
                tree,
                node,
                renderer,
                clipboard: MemoryClipboard::default(),
                bounds,
                probe_events,
                overlay_point,
                base_point,
            }
        }

        fn send_at(&mut self, point: Point, event: &Event) -> (Vec<Message>, iced::event::Status) {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            self.element.as_widget_mut().update(
                &mut self.tree,
                event,
                layout::Layout::new(&self.node),
                mouse::Cursor::Available(point),
                &self.renderer,
                &mut self.clipboard,
                &mut shell,
                &self.bounds,
            );
            let status = shell.event_status();
            drop(shell);
            (messages, status)
        }

        fn press(
            &mut self,
            point: Point,
            button: mouse::Button,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(point, &Event::Mouse(mouse::Event::ButtonPressed(button)))
        }

        fn release(
            &mut self,
            point: Point,
            button: mouse::Button,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(point, &Event::Mouse(mouse::Event::ButtonReleased(button)))
        }

        fn wheel(&mut self, point: Point) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                point,
                &Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                }),
            )
        }

        fn probe_events(&self) -> Vec<ProbeEvent> {
            self.probe_events.borrow().clone()
        }

        fn clear_probe_events(&self) {
            self.probe_events.borrow_mut().clear();
        }
    }

    fn named_key(
        key: keyboard::key::Named,
        code: keyboard::key::Code,
        modifiers: keyboard::Modifiers,
    ) -> Event {
        let key = keyboard::Key::Named(key);
        Event::Keyboard(keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: keyboard::key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    #[test]
    fn command_shortcuts_with_text_are_captured_once_without_query_edits() {
        let cases = [
            ("s", keyboard::key::Code::KeyS, "s", 0),
            ("o", keyboard::key::Code::KeyO, "o", 1),
            ("f", keyboard::key::Code::KeyF, "f", 2),
        ];
        for (character, code, text, expected) in cases {
            let mut harness = SearchInputHarness::new("edge");
            harness.focus();
            let (messages, status) = harness.send_key(
                character,
                code,
                keyboard::Modifiers::COMMAND,
                Some(text),
                false,
            );
            assert_eq!(status, iced::event::Status::Captured);
            assert_eq!(messages.len(), 1);
            match expected {
                0 => assert!(matches!(messages[0], Message::SaveLayout)),
                1 => assert!(matches!(messages[0], Message::OpenFile)),
                2 => assert!(matches!(messages[0], Message::SearchFocus)),
                _ => unreachable!(),
            }

            let (repeated, status) = harness.send_key(
                character,
                code,
                keyboard::Modifiers::COMMAND,
                Some(text),
                true,
            );
            assert_eq!(status, iced::event::Status::Captured);
            assert!(repeated.is_empty());

            let (selected, status) = harness.send_key(
                "a",
                keyboard::key::Code::KeyA,
                keyboard::Modifiers::COMMAND,
                Some("a"),
                false,
            );
            assert_eq!(status, iced::event::Status::Captured);
            assert!(selected.is_empty());
            let (copied, status) = harness.send_key(
                "c",
                keyboard::key::Code::KeyC,
                keyboard::Modifiers::COMMAND,
                Some("c"),
                false,
            );
            assert_eq!(status, iced::event::Status::Captured);
            assert!(copied.is_empty());
            assert_eq!(harness.clipboard(), Some("edge"));
        }
    }

    #[test]
    fn selected_text_survives_save_and_undo_commands() {
        let mut harness = SearchInputHarness::new("edge");
        harness.focus();
        let (selected, status) = harness.send_key(
            "a",
            keyboard::key::Code::KeyA,
            keyboard::Modifiers::COMMAND,
            Some("a"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(selected.is_empty());

        let (saved, status) = harness.send_key(
            "s",
            keyboard::key::Code::KeyS,
            keyboard::Modifiers::COMMAND,
            Some("s"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(saved.as_slice(), [Message::SaveLayout]));

        let (undo, status) = harness.send_key(
            "z",
            keyboard::key::Code::KeyZ,
            keyboard::Modifiers::COMMAND,
            Some("z"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(undo.is_empty());

        let (redo, status) = harness.send_key(
            "z",
            keyboard::key::Code::KeyZ,
            keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT,
            Some("Z"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(redo.is_empty());

        let (copied, status) = harness.send_key(
            "c",
            keyboard::key::Code::KeyC,
            keyboard::Modifiers::COMMAND,
            Some("c"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(copied.is_empty());
        assert_eq!(harness.clipboard(), Some("edge"));
    }

    #[test]
    fn search_selection_survives_save_and_open_rerenders_without_character_leak() {
        let mut harness = SearchInputHarness::new("edge");
        harness.focus();
        let (selected, status) = harness.send_key(
            "a",
            keyboard::key::Code::KeyA,
            keyboard::Modifiers::COMMAND,
            Some("a"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(selected.is_empty());

        for (character, code) in [
            ("s", keyboard::key::Code::KeyS),
            ("o", keyboard::key::Code::KeyO),
        ] {
            let (messages, status) = harness.send_key(
                character,
                code,
                keyboard::Modifiers::COMMAND,
                Some(character),
                false,
            );
            assert_eq!(status, iced::event::Status::Captured);
            if character == "s" {
                assert!(matches!(messages.as_slice(), [Message::SaveLayout]));
            } else {
                assert!(matches!(messages.as_slice(), [Message::OpenFile]));
            }

            harness.rerender("edge");
            let (copied, status) = harness.send_key(
                "c",
                keyboard::key::Code::KeyC,
                keyboard::Modifiers::COMMAND,
                Some("c"),
                false,
            );
            assert_eq!(status, iced::event::Status::Captured);
            assert!(copied.is_empty());
            assert_eq!(harness.clipboard(), Some("edge"));
        }

        let (typed, status) = harness.send_key(
            "z",
            keyboard::key::Code::KeyZ,
            keyboard::Modifiers::empty(),
            Some("z"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            typed.as_slice(),
            [Message::SearchChanged(value)] if value == "z"
        ));
    }

    #[test]
    fn cut_copy_paste_chinese_ime_letters_and_enter_remain_intact() {
        let mut harness = SearchInputHarness::new("edge");
        harness.focus();

        let (selected, status) = harness.send_key(
            "a",
            keyboard::key::Code::KeyA,
            keyboard::Modifiers::COMMAND,
            Some("a"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(selected.is_empty());

        let (copied, status) = harness.send_key(
            "c",
            keyboard::key::Code::KeyC,
            keyboard::Modifiers::COMMAND,
            Some("c"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(copied.is_empty());
        assert_eq!(harness.clipboard(), Some("edge"));

        let (cut, status) = harness.send_key(
            "x",
            keyboard::key::Code::KeyX,
            keyboard::Modifiers::COMMAND,
            Some("x"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            cut.as_slice(),
            [Message::SearchChanged(query)] if query.is_empty()
        ));
        assert_eq!(harness.clipboard(), Some("edge"));

        let (pasted, status) = harness.send_key(
            "v",
            keyboard::key::Code::KeyV,
            keyboard::Modifiers::COMMAND,
            Some("v"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            pasted.as_slice(),
            [Message::SearchChanged(query)] if query == "edge"
        ));

        let (typed, status) = harness.send_key(
            "z",
            keyboard::key::Code::KeyZ,
            keyboard::Modifiers::empty(),
            Some("z"),
            false,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            typed.as_slice(),
            [Message::SearchChanged(query)] if query == "edgez"
        ));

        let (ime, status) = harness.send(&Event::InputMethod(input_method::Event::Commit(
            "中文".into(),
        )));
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            ime.as_slice(),
            [Message::SearchChanged(query)] if query == "edgez中文"
        ));

        let (submitted, status) = harness.send(&named_key(
            keyboard::key::Named::Enter,
            keyboard::key::Code::Enter,
            keyboard::Modifiers::empty(),
        ));
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(submitted.as_slice(), [Message::SearchSubmit]));

        let (dismissed, status) = harness.send(&named_key(
            keyboard::key::Named::Escape,
            keyboard::key::Code::Escape,
            keyboard::Modifiers::empty(),
        ));
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(dismissed.as_slice(), [Message::SearchDismiss]));
    }

    #[test]
    fn captured_event_mapping_is_limited_to_global_shortcuts_and_escape() {
        let command = keyboard::Modifiers::COMMAND;
        for (character, code, expected) in [
            ('s', keyboard::key::Code::KeyS, "save"),
            ('o', keyboard::key::Code::KeyO, "open"),
            ('f', keyboard::key::Code::KeyF, "focus"),
        ] {
            let event = keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(character.to_string().into()),
                modified_key: keyboard::Key::Character(character.to_string().into()),
                physical_key: keyboard::key::Physical::Code(code),
                location: keyboard::Location::Standard,
                modifiers: command,
                text: Some(character.to_string().into()),
                repeat: false,
            };
            assert!(
                matches!(
                    search_focused_action(&event),
                    Some(SearchFocusedAction::Publish(_))
                ),
                "{expected}"
            );
        }
        for (character, code) in [
            ('a', keyboard::key::Code::KeyA),
            ('c', keyboard::key::Code::KeyC),
            ('x', keyboard::key::Code::KeyX),
            ('v', keyboard::key::Code::KeyV),
        ] {
            let event = keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(character.to_string().into()),
                modified_key: keyboard::Key::Character(character.to_string().into()),
                physical_key: keyboard::key::Physical::Code(code),
                location: keyboard::Location::Standard,
                modifiers: command,
                text: Some(character.to_string().into()),
                repeat: false,
            };
            assert!(search_focused_action(&event).is_none());
        }
        let plain = keyboard::Event::KeyPressed {
            key: keyboard::Key::Character("中".into()),
            modified_key: keyboard::Key::Character("中".into()),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: Some("中".into()),
            repeat: false,
        };
        assert!(search_focused_action(&plain).is_none());
    }

    #[test]
    fn dropdown_surface_restores_real_text_focus_and_outside_click_exits() {
        let mut harness = SearchSurfaceHarness::new("edge");
        let (opened, status) = harness.click(harness.input_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            opened.as_slice(),
            [
                Message::KeepPointerRegion(PointerRegionKind::SearchInput),
                Message::WorkbenchPointerPressed
            ]
        ));
        let (released, status) = harness.release(harness.input_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        let (typed, status) = harness.type_text("z");
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(typed.as_slice(), [Message::SearchChanged(value)] if value == "edgez"));

        let (retained, status) = harness.click(harness.title_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            retained.as_slice(),
            [
                Message::KeepPointerRegion(PointerRegionKind::Search),
                Message::WorkbenchPointerPressed
            ]
        ));
        let (released, status) = harness.release(harness.title_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        let (unfocused, status) = harness.type_text("x");
        assert_eq!(status, iced::event::Status::Ignored);
        assert!(unfocused.is_empty());

        harness.focus_search();
        let (refocused, status) = harness.type_text("x");
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(refocused.as_slice(), [Message::SearchChanged(value)] if value == "edgezx")
        );

        harness.click(harness.input_point);
        let (outside, status) = harness.click(harness.outside_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            outside.as_slice(),
            [Message::WorkbenchPointerPressed]
        ));
        let (released, status) = harness.release(harness.outside_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        let (unfocused, status) = harness.type_text("q");
        assert_eq!(status, iced::event::Status::Ignored);
        assert!(unfocused.is_empty());
    }

    #[test]
    fn pagination_click_keeps_search_open_for_further_typing() {
        let mut harness = SearchSurfaceHarness::new("edge");
        harness.click(harness.input_point);
        let (released, status) = harness.release(harness.input_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        let (pressed, status) = harness.click(harness.page_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            pressed.as_slice(),
            [
                Message::KeepPointerRegion(PointerRegionKind::Search),
                Message::WorkbenchPointerPressed
            ]
        ));
        let (released, status) = harness.release(harness.page_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(released.as_slice(), [Message::SearchPage(1)]),
            "unexpected release messages: {released:?}"
        );

        harness.focus_search();
        let (typed, status) = harness.type_text("s");
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(typed.as_slice(), [Message::SearchChanged(value)] if value == "edges"));
    }

    #[test]
    fn pointer_regions_block_buttons_and_wheel_without_trapping_base_release() {
        for announce in [true, false] {
            let mut harness = PointerStackHarness::new(
                announce.then_some(Message::KeepPointerRegion(PointerRegionKind::Search)),
            );

            let (pressed, status) = harness.press(harness.overlay_point, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Captured);
            if announce {
                assert!(matches!(
                    pressed.as_slice(),
                    [Message::KeepPointerRegion(PointerRegionKind::Search)]
                ));
            } else {
                assert!(pressed.is_empty());
            }
            assert!(harness.probe_events().is_empty());
            let (released, status) = harness.release(harness.overlay_point, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(matches!(released.as_slice(), [Message::SearchPage(7)]));
            assert!(harness.probe_events().is_empty());

            harness.clear_probe_events();
            let (pressed, status) = harness.press(harness.base_point, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(pressed.is_empty());
            assert_eq!(
                harness.probe_events(),
                [ProbeEvent::MousePressed(mouse::Button::Left)]
            );
            let (released, status) = harness.release(harness.overlay_point, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(released.is_empty());
            assert_eq!(
                harness.probe_events(),
                [
                    ProbeEvent::MousePressed(mouse::Button::Left),
                    ProbeEvent::MouseReleased(mouse::Button::Left)
                ]
            );

            harness.clear_probe_events();
            let (pressed, status) = harness.press(harness.overlay_point, mouse::Button::Middle);
            assert_eq!(status, iced::event::Status::Captured);
            if announce {
                assert!(matches!(
                    pressed.as_slice(),
                    [Message::KeepPointerRegion(PointerRegionKind::Search)]
                ));
            } else {
                assert!(pressed.is_empty());
            }
            let (released, status) = harness.release(harness.overlay_point, mouse::Button::Middle);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(released.is_empty());
            assert!(harness.probe_events().is_empty());

            harness.clear_probe_events();
            let (pressed, status) = harness.press(harness.base_point, mouse::Button::Middle);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(pressed.is_empty());
            let (released, status) = harness.release(harness.overlay_point, mouse::Button::Middle);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(released.is_empty());
            assert_eq!(
                harness.probe_events(),
                [
                    ProbeEvent::MousePressed(mouse::Button::Middle),
                    ProbeEvent::MouseReleased(mouse::Button::Middle)
                ]
            );

            harness.clear_probe_events();
            let (wheel, status) = harness.wheel(harness.overlay_point);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(wheel.is_empty());
            assert!(harness.probe_events().is_empty());

            let (wheel, status) = harness.wheel(harness.base_point);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(wheel.is_empty());
            assert_eq!(harness.probe_events(), [ProbeEvent::Wheel]);

            harness.clear_probe_events();
            let (pressed, status) = harness.press(harness.overlay_point, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Captured);
            if announce {
                assert!(matches!(
                    pressed.as_slice(),
                    [Message::KeepPointerRegion(PointerRegionKind::Search)]
                ));
            } else {
                assert!(pressed.is_empty());
            }
            let (moved, status) = harness.send_at(
                harness.base_point,
                &Event::Mouse(mouse::Event::CursorMoved {
                    position: harness.base_point,
                }),
            );
            assert_eq!(status, iced::event::Status::Captured);
            assert!(moved.is_empty());
            assert!(harness.probe_events().is_empty());
            let (wheel, status) = harness.wheel(harness.base_point);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(wheel.is_empty());
            assert!(harness.probe_events().is_empty());
            let (released, status) = harness.release(harness.base_point, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(released.is_empty());
            assert!(harness.probe_events().is_empty());
        }
    }

    #[test]
    fn repeat_save_open_and_search_commands_are_suppressed_after_guard_unmount() {
        for (character, code, expected) in [
            ('s', keyboard::key::Code::KeyS, true),
            ('o', keyboard::key::Code::KeyO, true),
            ('f', keyboard::key::Code::KeyF, true),
        ] {
            let repeated = keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(character.to_string().into()),
                modified_key: keyboard::Key::Character(character.to_string().into()),
                physical_key: keyboard::key::Physical::Code(code),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::COMMAND,
                text: Some(character.to_string().into()),
                repeat: true,
            };
            assert_eq!(suppresses_repeat_command(&repeated), expected);
        }
        let undirected = keyboard::Event::KeyPressed {
            key: keyboard::Key::Character("z".into()),
            modified_key: keyboard::Key::Character("z".into()),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyZ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::COMMAND,
            text: Some("z".into()),
            repeat: true,
        };
        assert!(!suppresses_repeat_command(&undirected));
    }
}
