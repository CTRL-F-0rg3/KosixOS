use std::collections::HashMap;
use std::any::{Any, TypeId};

use crate::emath::{Pos2, Rect, Vec2};
use crate::id::{Id, LayerId};

/// Per-widget state of any type, keyed by id.
#[derive(Default)]
pub struct IdTypeMap {
    map: HashMap<(Id, TypeId), Box<dyn Any>>,
}

impl IdTypeMap {
    pub fn get_temp<T: 'static + Clone>(&self, id: Id) -> Option<T> {
        self.map.get(&(id, TypeId::of::<T>())).and_then(|b| b.downcast_ref::<T>()).cloned()
    }

    pub fn get_persisted<T: 'static + Clone>(&self, id: Id) -> Option<T> {
        self.get_temp(id)
    }

    pub fn insert_temp<T: 'static>(&mut self, id: Id, value: T) {
        self.map.insert((id, TypeId::of::<T>()), Box::new(value));
    }

    pub fn insert_persisted<T: 'static>(&mut self, id: Id, value: T) {
        self.insert_temp(id, value);
    }

    pub fn get_temp_mut_or_insert_with<T: 'static>(&mut self, id: Id, make: impl FnOnce() -> T) -> &mut T {
        self.map.entry((id, TypeId::of::<T>())).or_insert_with(|| Box::new(make())).downcast_mut::<T>().expect("typed entry")
    }

    pub fn get_temp_mut_or<T: 'static>(&mut self, id: Id, default: T) -> &mut T {
        self.get_temp_mut_or_insert_with(id, || default)
    }

    pub fn get_temp_mut_or_default<T: 'static + Default>(&mut self, id: Id) -> &mut T {
        self.get_temp_mut_or_insert_with(id, T::default)
    }

    pub fn get_persisted_mut_or_default<T: 'static + Default>(&mut self, id: Id) -> &mut T {
        self.get_temp_mut_or_default(id)
    }

    pub fn remove<T: 'static>(&mut self, id: Id) {
        self.map.remove(&(id, TypeId::of::<T>()));
    }

    pub fn remove_temp<T: 'static>(&mut self, id: Id) -> Option<T> {
        self.map.remove(&(id, TypeId::of::<T>())).and_then(|b| b.downcast::<T>().ok()).map(|b| *b)
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaState {
    pub pivot_pos: Pos2,
    pub size: Vec2,
    pub interactable: bool,
    pub(crate) last_frame: u64,
}

impl AreaState {
    pub fn rect(&self) -> Rect {
        Rect::from_min_size(self.pivot_pos, self.size)
    }
}

#[derive(Default)]
pub struct Memory {
    pub data: IdTypeMap,
    pub(crate) focus: Option<Id>,
    pub(crate) focus_prev: Option<Id>,
    pub(crate) focus_list: Vec<Id>,
    pub(crate) focus_list_now: Vec<Id>,
    pub(crate) popups: Vec<Id>,
    pub(crate) popup_opened_frame: u64,
    pub(crate) areas: HashMap<Id, AreaState>,
    pub(crate) order: Vec<LayerId>,
    pub(crate) active: Option<Id>,
    pub(crate) active_double: bool,
    pub(crate) dragging: Option<Id>,
    pub(crate) hover_since: Option<(Id, f64)>,
    pub(crate) anims: HashMap<Id, (f32, bool)>,
    pub(crate) frame_nr: u64,
}

impl Memory {
    pub fn request_focus(&mut self, id: Id) {
        self.focus = Some(id);
    }

    pub fn surrender_focus(&mut self, id: Id) {
        if self.focus == Some(id) {
            self.focus = None;
        }
    }

    pub fn has_focus(&self, id: Id) -> bool {
        self.focus == Some(id)
    }

    pub fn focused(&self) -> Option<Id> {
        self.focus
    }

    pub fn stop_text_input(&mut self) {
        self.focus = None;
    }

    pub fn is_popup_open(&self, id: Id) -> bool {
        self.popups.contains(&id)
    }

    pub fn any_popup_open(&self) -> bool {
        !self.popups.is_empty()
    }

    pub fn open_popup(&mut self, id: Id) {
        if !self.popups.contains(&id) {
            self.popups.clear();
            self.popups.push(id);
            self.popup_opened_frame = self.frame_nr;
        }
    }

    /// Opens a popup on top of `parent`, keeping the parent open (submenus).
    pub fn open_child_popup(&mut self, parent: Id, id: Id) {
        if let Some(i) = self.popups.iter().position(|&p| p == parent) {
            self.popups.truncate(i + 1);
        }
        if !self.popups.contains(&id) {
            self.popups.push(id);
            self.popup_opened_frame = self.frame_nr;
        }
    }

    pub fn close_popup(&mut self) {
        self.popups.clear();
    }

    pub fn close_popup_id(&mut self, id: Id) {
        if let Some(i) = self.popups.iter().position(|&p| p == id) {
            self.popups.truncate(i);
        }
    }

    pub fn toggle_popup(&mut self, id: Id) {
        if self.is_popup_open(id) {
            self.close_popup_id(id);
        } else {
            self.open_popup(id);
        }
    }

    pub fn is_anything_being_dragged(&self) -> bool {
        self.dragging.is_some()
    }

    pub fn is_being_dragged(&self, id: Id) -> bool {
        self.dragging == Some(id)
    }

    pub fn area_rect(&self, id: Id) -> Option<Rect> {
        self.areas.get(&id).map(AreaState::rect)
    }

    pub fn reset_areas(&mut self) {
        self.areas.clear();
    }

    pub fn layer_ids(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.order.iter().copied()
    }
}
