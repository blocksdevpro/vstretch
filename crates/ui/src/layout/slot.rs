//! Tells a row where it stands in its card, so its fill follows the card's
//! rounded corners. A row is built on its own and can't know.

use std::cell::Cell;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, Styled, Window, prelude::FluentBuilder, px,
};

use crate::theme::RADIUS_SURFACE;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Place {
    pub first: bool,
    pub last: bool,
}

thread_local! {
    static PLACE: Cell<Place> = const { Cell::new(Place { first: false, last: false }) };
}

impl Place {
    /// Of the row that is being built now.
    pub fn current() -> Self {
        PLACE.get()
    }

    /// Rounds a row where it fills the card's corners, inside the 1 px border.
    pub fn round<E: Styled + FluentBuilder>(self, row: E) -> E {
        let radius = RADIUS_SURFACE - px(1.);
        row.when(self.first, |this| this.rounded_t(radius))
            .when(self.last, |this| this.rounded_b(radius))
    }
}

/// Holds one row of a card.
pub(super) struct Slot {
    pub place: Place,
    pub row: AnyElement,
}

impl Element for Slot {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let outer = PLACE.replace(self.place);
        let layout = self.row.request_layout(window, cx);
        PLACE.set(outer);
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.row.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.row.paint(window, cx);
    }
}
