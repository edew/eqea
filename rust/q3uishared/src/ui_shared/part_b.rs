// ui_shared.c lines 1299-2907: from Item_EnableShowViaCvar to
// Item_Text_AutoWrapped_Paint. Focus, mouse enter/leave, the per-type key
// handlers (list box, yes/no, multi, text field, slider, bind is in part C),
// the scroll capture functions, cursor movement between items, cinematics
// closing, Menu_HandleKey, and the text extents/colour/auto-wrapped text.
//
// Found in the C (undefined behaviour, made defined here):
// - Item_SetFocus: an item with a NULL parent dereferences NULL in the
//   final loop over parent->items; an item always has its menu here.
// - Item_Slider_ThumbPosition: editDef NULL with item->cvar NULL reads
//   editDef->minVal through NULL; returns x here (before getCVarValue).
// - Item_TextField_HandleKey: an item->cursorPos past the cvar string's
//   length (or negative) gives memmove a negative (huge size_t) length, and
//   inserting into a 1023-character buffer writes past buff; the move and
//   the write are skipped where they would leave buff.
// - Menu_SetPrevCursorItem / Menu_SetNextCursorItem read menu->items[-1]
//   and menu->items[itemCount] (past the array when itemCount is
//   MAX_MENUITEMS); an index outside the items is no item here (the C's
//   NULL pointer there, unless the menu's disableColor made items[-1] one).
// - Menus_Activate and Menu_HandleKey run a script on an itemDef_t on the
//   stack with only parent set; the rest is zeroed here (UiShared::stackItem).
// - Item_Text_AutoWrapped_Paint: a run of over 1023 characters without a
//   break overruns buff; the copy stops at the bound here.
//
// Type data (the C's `void *typeData` cast to the struct the function
// expects): the list box, edit field and multi functions read the item's
// TypeData as the struct they want, a copy of it (the default where the
// item's data is another kind or none, as the C's NULL is the nearest
// defined), and write a changed copy back where the kind matches (and drop
// the write where it does not).
//
// Callbacks are called with no borrow of the state held (they may re-enter),
// so strings are copied out of the pool first (pb_cs), and a callback's
// out-value that is a field of an item (ownerDrawHandleKey's `special`) is a
// copy written back.

use q3shared::c_ftoi as pb_ftoi;

/// The pool string `p` copied (None for the C's NULL)
fn pb_cs(dc: &mut dyn UiHost, p: Option<PStr>) -> Option<CString> {
    p.map(|p| dc.sh().str(p).to_owned())
}

/// The pool string `p`, "" for the C's NULL
fn pb_cs0(dc: &mut dyn UiHost, p: Option<PStr>) -> CString {
    pb_cs(dc, p).unwrap_or_default()
}

/// Item_RunScript(item, s) with s the pool string `p` (NULL runs nothing)
fn pb_run(dc: &mut dyn UiHost, item: ItemRef, p: Option<PStr>) {
    if let Some(s) = pb_cs(dc, p) {
        Item_RunScript(dc, item, &s);
    }
}

/// (DC->cursorx, DC->cursory)
fn pb_cursor(dc: &mut dyn UiHost) -> (f32, f32) {
    let d = &dc.sh().DC;
    (d.cursorx as f32, d.cursory as f32)
}

/// DC->realTime
fn pb_rt(dc: &mut dyn UiHost) -> c_int {
    dc.sh().DC.realTime
}

/// strlen of a buffer
fn pb_strlen(b: &[c_char]) -> usize {
    q3core::cstr_raw::cstr(b).to_bytes().len()
}

/// The item's list box data (the default if it has another kind)
fn pb_lb(dc: &mut dyn UiHost, item: ItemRef) -> listBoxDef_t {
    match dc.sh().item(item).typeData {
        TypeData::ListBox(l) => l,
        _ => listBoxDef_t::default(),
    }
}

/// Stores `l` as the item's list box data (nothing if it has another kind)
fn pb_set_lb(dc: &mut dyn UiHost, item: ItemRef, l: &listBoxDef_t) {
    if let TypeData::ListBox(d) = &mut dc.sh().item_mut(item).typeData {
        *d = *l;
    }
}

/// The item's edit field data (None: the C's NULL, or another kind)
fn pb_ef(dc: &mut dyn UiHost, item: ItemRef) -> Option<editFieldDef_t> {
    match dc.sh().item(item).typeData {
        TypeData::EditField(e) => Some(e),
        _ => None,
    }
}

/// Stores `e` as the item's edit field data (nothing if it has another kind)
fn pb_set_ef(dc: &mut dyn UiHost, item: ItemRef, e: &editFieldDef_t) {
    if let TypeData::EditField(d) = &mut dc.sh().item_mut(item).typeData {
        *d = *e;
    }
}

/// The item's multi data (None: the C's NULL, or another kind)
fn pb_multi(dc: &mut dyn UiHost, item: ItemRef) -> Option<multiDef_t> {
    match dc.sh().item(item).typeData {
        TypeData::Multi(m) => Some(m),
        _ => None,
    }
}

/// The window `w` names
fn pb_win(dc: &mut dyn UiHost, w: WinRef) -> &mut Window {
    let s = dc.sh();
    match w {
        WinRef::Menu(m) => &mut s.menu_mut(m).window,
        WinRef::Item(i) => &mut s.item_mut(i).window,
    }
}

/// Item `i` of the menu (None outside the menu's items: the C's NULL)
fn pb_slot(dc: &mut dyn UiHost, menu: MenuRef, i: c_int) -> Option<ItemRef> {
    if i >= 0 && (i as usize) < dc.sh().menu(menu).items.len() {
        Some(ItemRef::new(menu, i as usize))
    } else {
        None
    }
}

/// The scripts' stack item with the menu as its parent and the rest zeroed
fn pb_stack(dc: &mut dyn UiHost, menu: MenuRef) -> ItemRef {
    let s = &mut dc.sh().stackItem;
    *s = itemDef_t::default();
    s.parent = Idx::some(menu);
    ItemRef::stack(menu)
}

pub fn Item_EnableShowViaCvar(dc: &mut dyn UiHost, item: ItemRef, flag: c_int) -> qboolean {
    let mut script: [c_char; 1024] = [0; 1024];
    let (enableCvar, cvarTest, cvarFlags) = {
        let it = dc.sh().item(item);
        (it.enableCvar, it.cvarTest, it.cvarFlags)
    };
    let enableCvar = pb_cs0(dc, enableCvar);
    let cvarTest = pb_cs0(dc, cvarTest);
    if !enableCvar.is_empty() && !cvarTest.is_empty() {
        let mut buff: [c_char; 1024] = [0; 1024];
        dc.getCVarString(&cvarTest, &mut buff);

        Q_strcat(&mut script, &enableCvar);
        let mut p: Option<&[c_char]> = Some(&script);
        loop {
            let mut val: Option<PStr> = None;
            // expect value then ; or NULL, NULL ends list
            if String_Parse(dc, &mut p, &mut val) == 0 {
                return if cvarFlags & flag != 0 { qfalse } else { qtrue };
            }
            let val = pb_cs0(dc, val);

            if val.to_bytes() == b";" {
                continue;
            }

            // enable it if any of the values are true
            if cvarFlags & flag != 0 {
                if Q_stricmp(&q3core::cstr_raw::cstr(&buff), &val) == 0 {
                    return qtrue;
                }
            } else {
                // disable it if any of the values are true
                if Q_stricmp(&q3core::cstr_raw::cstr(&buff), &val) == 0 {
                    return qfalse;
                }
            }
        }
        // (the C's return after the endless loop is unreachable)
    }
    qtrue
}

// will optionaly set focus to this item
pub fn Item_SetFocus(dc: &mut dyn UiHost, item: ItemRef, x: f32, y: f32) -> qboolean {
    // the focus sound: the item's if it has one, else DC->Assets.itemFocusSound
    let mut itemSound = false;
    let mut playSound: qboolean = qfalse;
    let parent: MenuRef = item.menu();
    // sanity check, non-null, not a decoration and does not already have the focus
    let (flags, cvarFlags) = {
        let it = dc.sh().item(item);
        (it.window.flags, it.cvarFlags)
    };
    if flags & WINDOW_DECORATION != 0 || flags & WINDOW_HASFOCUS != 0 || flags & WINDOW_VISIBLE == 0 {
        return qfalse;
    }

    // items can be enabled and disabled based on cvars
    if cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(dc, item, CVAR_ENABLE) == 0 {
        return qfalse;
    }

    if cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 && Item_EnableShowViaCvar(dc, item, CVAR_SHOW) == 0 {
        return qfalse;
    }

    let oldFocus = Menu_ClearFocus(dc, parent);

    let (type_, textRect, focusSound) = {
        let it = dc.sh().item(item);
        (it.type_, it.textRect, it.focusSound)
    };
    if type_ == ITEM_TYPE_TEXT {
        let mut r: rectDef_t = textRect;
        r.y -= r.h;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            dc.sh().item_mut(item).window.flags |= WINDOW_HASFOCUS;
            if focusSound != 0 {
                itemSound = true;
            }
            playSound = qtrue;
        } else if let Some(oldFocus) = oldFocus {
            let onFocus = {
                let it = dc.sh().item_mut(oldFocus);
                it.window.flags |= WINDOW_HASFOCUS;
                it.onFocus
            };
            if onFocus.is_some() {
                pb_run(dc, oldFocus, onFocus);
            }
        }
    } else {
        let onFocus = {
            let it = dc.sh().item_mut(item);
            it.window.flags |= WINDOW_HASFOCUS;
            it.onFocus
        };
        if onFocus.is_some() {
            pb_run(dc, item, onFocus);
        }
        if focusSound != 0 {
            itemSound = true;
        }
        playSound = qtrue;
    }

    if playSound != 0 {
        let sfx = if itemSound { dc.sh().item(item).focusSound } else { dc.sh().DC.Assets.itemFocusSound };
        dc.startLocalSound(sfx, CHAN_LOCAL_SOUND as c_int);
    }

    // the item's place among its menu's items
    if item.slot != ItemRef::STACK && (item.slot as c_int) < dc.sh().menu(parent).itemCount {
        dc.sh().menu_mut(parent).cursorItem = item.slot as c_int;
    }

    qtrue
}

pub fn Item_ListBox_MaxScroll(dc: &mut dyn UiHost, item: ItemRef) -> c_int {
    let listPtr = pb_lb(dc, item);
    let special = dc.sh().item(item).special;
    let count: c_int = dc.feederCount(special);
    let max: c_int;

    let it = dc.sh().item(item);
    if it.window.flags & WINDOW_HORIZONTAL != 0 {
        max = pb_ftoi(count as f32 - (it.window.rect.w / listPtr.elementWidth) + 1.0);
    } else {
        max = pb_ftoi(count as f32 - (it.window.rect.h / listPtr.elementHeight) + 1.0);
    }
    if max < 0 {
        return 0;
    }
    max
}

pub fn Item_ListBox_ThumbPosition(dc: &mut dyn UiHost, item: ItemRef) -> c_int {
    let max: f32;
    let mut pos: f32;
    let size: f32;
    let listPtr = pb_lb(dc, item);

    max = Item_ListBox_MaxScroll(dc, item) as f32;
    let it = dc.sh().item(item);
    if it.window.flags & WINDOW_HORIZONTAL != 0 {
        size = it.window.rect.w - (SCROLLBAR_SIZE * 2.0) - 2.0;
        if max > 0.0 {
            pos = (size - SCROLLBAR_SIZE) / max;
        } else {
            pos = 0.0;
        }
        pos *= listPtr.startPos as f32;
        pb_ftoi((it.window.rect.x + 1.0) + SCROLLBAR_SIZE + pos)
    } else {
        size = it.window.rect.h - (SCROLLBAR_SIZE * 2.0) - 2.0;
        if max > 0.0 {
            pos = (size - SCROLLBAR_SIZE) / max;
        } else {
            pos = 0.0;
        }
        pos *= listPtr.startPos as f32;
        pb_ftoi((it.window.rect.y + 1.0) + SCROLLBAR_SIZE + pos)
    }
}

pub fn Item_ListBox_ThumbDrawPosition(dc: &mut dyn UiHost, item: ItemRef) -> c_int {
    let min: c_int;
    let max: c_int;

    if dc.sh().itemCapture == Some(item) {
        let rect = dc.sh().item(item).window.rect;
        let flags = dc.sh().item(item).window.flags;
        let (cx, cy) = pb_cursor(dc);
        if flags & WINDOW_HORIZONTAL != 0 {
            min = pb_ftoi(rect.x + SCROLLBAR_SIZE + 1.0);
            max = pb_ftoi((rect.x + rect.w) - 2.0 * SCROLLBAR_SIZE - 1.0);
            if cx >= min as f32 + SCROLLBAR_SIZE / 2.0 && cx <= max as f32 + SCROLLBAR_SIZE / 2.0 {
                pb_ftoi(cx - SCROLLBAR_SIZE / 2.0)
            } else {
                Item_ListBox_ThumbPosition(dc, item)
            }
        } else {
            min = pb_ftoi(rect.y + SCROLLBAR_SIZE + 1.0);
            max = pb_ftoi((rect.y + rect.h) - 2.0 * SCROLLBAR_SIZE - 1.0);
            if cy >= min as f32 + SCROLLBAR_SIZE / 2.0 && cy <= max as f32 + SCROLLBAR_SIZE / 2.0 {
                pb_ftoi(cy - SCROLLBAR_SIZE / 2.0)
            } else {
                Item_ListBox_ThumbPosition(dc, item)
            }
        }
    } else {
        Item_ListBox_ThumbPosition(dc, item)
    }
}

pub fn Item_Slider_ThumbPosition(dc: &mut dyn UiHost, item: ItemRef) -> f32 {
    let mut value: f32;
    let range: f32;
    let mut x: f32;
    let editDef = pb_ef(dc, item);

    let it = dc.sh().item(item);
    if it.text.is_some() {
        x = it.textRect.x + it.textRect.w + 8.0;
    } else {
        x = it.window.rect.x;
    }
    let cvar = it.cvar;

    // (the C also returns x for no editDef with no cvar, which would
    // otherwise read editDef->minVal through NULL)
    let Some(editDef) = editDef else {
        return x;
    };

    let cvar = pb_cs0(dc, cvar);
    value = dc.getCVarValue(&cvar);

    if value < editDef.minVal {
        value = editDef.minVal;
    } else if value > editDef.maxVal {
        value = editDef.maxVal;
    }

    range = editDef.maxVal - editDef.minVal;
    value -= editDef.minVal;
    value /= range;
    //value /= (editDef->maxVal - editDef->minVal);
    value = value * SLIDER_WIDTH;
    x += value;
    // vm fuckage
    //x = x + (((float)value / editDef->maxVal) * SLIDER_WIDTH);
    x
}

pub fn Item_Slider_OverSlider(dc: &mut dyn UiHost, item: ItemRef, x: f32, y: f32) -> c_int {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    r.x = Item_Slider_ThumbPosition(dc, item) - (SLIDER_THUMB_WIDTH / 2.0);
    r.y = dc.sh().item(item).window.rect.y - 2.0;
    r.w = SLIDER_THUMB_WIDTH as f32;
    r.h = SLIDER_THUMB_HEIGHT as f32;

    if Rect_ContainsPoint(&r, x, y) != 0 {
        return WINDOW_LB_THUMB;
    }
    0
}

pub fn Item_ListBox_OverLB(dc: &mut dyn UiHost, item: ItemRef, x: f32, y: f32) -> c_int {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let thumbstart: c_int;

    let special = dc.sh().item(item).special;
    let _count: c_int = dc.feederCount(special);
    let (flags, rect) = {
        let it = dc.sh().item(item);
        (it.window.flags, it.window.rect)
    };
    if flags & WINDOW_HORIZONTAL != 0 {
        // check if on left arrow
        r.x = rect.x;
        r.y = (rect.y + rect.h) - SCROLLBAR_SIZE;
        r.w = SCROLLBAR_SIZE as f32;
        r.h = r.w;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_LEFTARROW;
        }
        // check if on right arrow
        r.x = (rect.x + rect.w) - SCROLLBAR_SIZE;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_RIGHTARROW;
        }
        // check if on thumb
        thumbstart = Item_ListBox_ThumbPosition(dc, item);
        r.x = thumbstart as f32;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_THUMB;
        }
        r.x = rect.x + SCROLLBAR_SIZE;
        r.w = thumbstart as f32 - r.x;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_PGUP;
        }
        r.x = thumbstart as f32 + SCROLLBAR_SIZE;
        r.w = (rect.x + rect.w) - SCROLLBAR_SIZE;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_PGDN;
        }
    } else {
        r.x = (rect.x + rect.w) - SCROLLBAR_SIZE;
        r.y = rect.y;
        r.w = SCROLLBAR_SIZE as f32;
        r.h = r.w;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_LEFTARROW;
        }
        r.y = (rect.y + rect.h) - SCROLLBAR_SIZE;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_RIGHTARROW;
        }
        thumbstart = Item_ListBox_ThumbPosition(dc, item);
        r.y = thumbstart as f32;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_THUMB;
        }
        r.y = rect.y + SCROLLBAR_SIZE;
        r.h = thumbstart as f32 - r.y;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_PGUP;
        }
        r.y = thumbstart as f32 + SCROLLBAR_SIZE;
        r.h = (rect.y + rect.h) - SCROLLBAR_SIZE;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            return WINDOW_LB_PGDN;
        }
    }
    0
}

pub fn Item_ListBox_MouseEnter(dc: &mut dyn UiHost, item: ItemRef, x: f32, y: f32) {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    dc.sh().item_mut(item).window.flags &=
        !(WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW | WINDOW_LB_THUMB | WINDOW_LB_PGUP | WINDOW_LB_PGDN);
    let over = Item_ListBox_OverLB(dc, item, x, y);
    dc.sh().item_mut(item).window.flags |= over;

    let mut listPtr = pb_lb(dc, item);
    let (flags, rect) = {
        let it = dc.sh().item(item);
        (it.window.flags, it.window.rect)
    };
    if flags & WINDOW_HORIZONTAL != 0 {
        if flags & (WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW | WINDOW_LB_THUMB | WINDOW_LB_PGUP | WINDOW_LB_PGDN) == 0 {
            // check for selection hit as we have exausted buttons and thumb
            if listPtr.elementStyle == LISTBOX_IMAGE {
                r.x = rect.x;
                r.y = rect.y;
                r.h = rect.h - SCROLLBAR_SIZE;
                r.w = rect.w - listPtr.drawPadding as f32;
                if Rect_ContainsPoint(&r, x, y) != 0 {
                    listPtr.cursorPos = pb_ftoi((x - r.x) / listPtr.elementWidth).wrapping_add(listPtr.startPos);
                    if listPtr.cursorPos >= listPtr.endPos {
                        listPtr.cursorPos = listPtr.endPos;
                    }
                }
            } else {
                // text hit..
            }
        }
    } else if flags & (WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW | WINDOW_LB_THUMB | WINDOW_LB_PGUP | WINDOW_LB_PGDN)
        == 0
    {
        r.x = rect.x;
        r.y = rect.y;
        r.w = rect.w - SCROLLBAR_SIZE;
        r.h = rect.h - listPtr.drawPadding as f32;
        if Rect_ContainsPoint(&r, x, y) != 0 {
            listPtr.cursorPos = pb_ftoi((y - 2.0 - r.y) / listPtr.elementHeight).wrapping_add(listPtr.startPos);
            if listPtr.cursorPos > listPtr.endPos {
                listPtr.cursorPos = listPtr.endPos;
            }
        }
    }
    pb_set_lb(dc, item, &listPtr);
}

pub fn Item_MouseEnter(dc: &mut dyn UiHost, item: ItemRef, x: f32, y: f32) {
    let (textRect, cvarFlags) = {
        let it = dc.sh().item(item);
        (it.textRect, it.cvarFlags)
    };
    let mut r: rectDef_t = textRect;
    r.y -= r.h;
    // in the text rect?

    // items can be enabled and disabled based on cvars
    if cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(dc, item, CVAR_ENABLE) == 0 {
        return;
    }

    if cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 && Item_EnableShowViaCvar(dc, item, CVAR_SHOW) == 0 {
        return;
    }

    if Rect_ContainsPoint(&r, x, y) != 0 {
        if dc.sh().item(item).window.flags & WINDOW_MOUSEOVERTEXT == 0 {
            let s = dc.sh().item(item).mouseEnterText;
            pb_run(dc, item, s);
            dc.sh().item_mut(item).window.flags |= WINDOW_MOUSEOVERTEXT;
        }
        if dc.sh().item(item).window.flags & WINDOW_MOUSEOVER == 0 {
            let s = dc.sh().item(item).mouseEnter;
            pb_run(dc, item, s);
            dc.sh().item_mut(item).window.flags |= WINDOW_MOUSEOVER;
        }
    } else {
        // not in the text rect
        if dc.sh().item(item).window.flags & WINDOW_MOUSEOVERTEXT != 0 {
            // if we were
            let s = dc.sh().item(item).mouseExitText;
            pb_run(dc, item, s);
            dc.sh().item_mut(item).window.flags &= !WINDOW_MOUSEOVERTEXT;
        }
        if dc.sh().item(item).window.flags & WINDOW_MOUSEOVER == 0 {
            let s = dc.sh().item(item).mouseEnter;
            pb_run(dc, item, s);
            dc.sh().item_mut(item).window.flags |= WINDOW_MOUSEOVER;
        }

        if dc.sh().item(item).type_ == ITEM_TYPE_LISTBOX {
            Item_ListBox_MouseEnter(dc, item, x, y);
        }
    }
}

pub fn Item_MouseLeave(dc: &mut dyn UiHost, item: ItemRef) {
    if dc.sh().item(item).window.flags & WINDOW_MOUSEOVERTEXT != 0 {
        let s = dc.sh().item(item).mouseExitText;
        pb_run(dc, item, s);
        dc.sh().item_mut(item).window.flags &= !WINDOW_MOUSEOVERTEXT;
    }
    let s = dc.sh().item(item).mouseExit;
    pb_run(dc, item, s);
    dc.sh().item_mut(item).window.flags &= !(WINDOW_LB_RIGHTARROW | WINDOW_LB_LEFTARROW);
}

pub fn Item_SetMouseOver(dc: &mut dyn UiHost, item: ItemRef, focus: qboolean) {
    let it = dc.sh().item_mut(item);
    if focus != 0 {
        it.window.flags |= WINDOW_MOUSEOVER;
    } else {
        it.window.flags &= !WINDOW_MOUSEOVER;
    }
}

pub fn Item_OwnerDraw_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int) -> qboolean {
    let (ownerDraw, ownerDrawFlags, mut special) = {
        let it = dc.sh().item(item);
        (it.window.ownerDraw, it.window.ownerDrawFlags, it.special)
    };
    // (the C passes &item->special; the callback gets a copy written back)
    let r = dc.ownerDrawHandleKey(ownerDraw, ownerDrawFlags, &mut special, key);
    dc.sh().item_mut(item).special = special;
    r
}

/// What Item_ListBox_HandleKey does after the list box data changed
#[derive(Copy, Clone, PartialEq, Eq)]
enum LbTail {
    /// nothing
    Nothing,
    /// the item's cursorPos becomes the list box's and the feeder is told
    Select,
    /// a click on the list: the double click script, then as Select
    /// if the cursor moved
    Click,
}

/// Item_ListBox_HandleKey's key handling on the list box data `l`: no
/// callback is called (the caller does the tail)
fn pb_lb_keys(
    l: &mut listBoxDef_t,
    rect: rectDef_t,
    flags: c_int,
    key: c_int,
    count: c_int,
    max: c_int,
) -> (qboolean, LbTail) {
    let viewmax: c_int;
    if flags & WINDOW_HORIZONTAL != 0 {
        viewmax = pb_ftoi(rect.w / l.elementWidth);
        if key == K_LEFTARROW as c_int || key == K_KP_LEFTARROW as c_int {
            if l.notselectable == 0 {
                l.cursorPos = l.cursorPos.wrapping_sub(1);
                if l.cursorPos < 0 {
                    l.cursorPos = 0;
                }
                if l.cursorPos < l.startPos {
                    l.startPos = l.cursorPos;
                }
                if l.cursorPos >= l.startPos.wrapping_add(viewmax) {
                    l.startPos = l.cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                }
                return (qtrue, LbTail::Select);
            } else {
                l.startPos = l.startPos.wrapping_sub(1);
                if l.startPos < 0 {
                    l.startPos = 0;
                }
            }
            return (qtrue, LbTail::Nothing);
        }
        if key == K_RIGHTARROW as c_int || key == K_KP_RIGHTARROW as c_int {
            if l.notselectable == 0 {
                l.cursorPos = l.cursorPos.wrapping_add(1);
                if l.cursorPos < l.startPos {
                    l.startPos = l.cursorPos;
                }
                if l.cursorPos >= count {
                    l.cursorPos = count.wrapping_sub(1);
                }
                if l.cursorPos >= l.startPos.wrapping_add(viewmax) {
                    l.startPos = l.cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                }
                return (qtrue, LbTail::Select);
            } else {
                l.startPos = l.startPos.wrapping_add(1);
                if l.startPos >= count {
                    l.startPos = count.wrapping_sub(1);
                }
            }
            return (qtrue, LbTail::Nothing);
        }
    } else {
        viewmax = pb_ftoi(rect.h / l.elementHeight);
        if key == K_UPARROW as c_int || key == K_KP_UPARROW as c_int {
            if l.notselectable == 0 {
                l.cursorPos = l.cursorPos.wrapping_sub(1);
                if l.cursorPos < 0 {
                    l.cursorPos = 0;
                }
                if l.cursorPos < l.startPos {
                    l.startPos = l.cursorPos;
                }
                if l.cursorPos >= l.startPos.wrapping_add(viewmax) {
                    l.startPos = l.cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                }
                return (qtrue, LbTail::Select);
            } else {
                l.startPos = l.startPos.wrapping_sub(1);
                if l.startPos < 0 {
                    l.startPos = 0;
                }
            }
            return (qtrue, LbTail::Nothing);
        }
        if key == K_DOWNARROW as c_int || key == K_KP_DOWNARROW as c_int {
            if l.notselectable == 0 {
                l.cursorPos = l.cursorPos.wrapping_add(1);
                if l.cursorPos < l.startPos {
                    l.startPos = l.cursorPos;
                }
                if l.cursorPos >= count {
                    l.cursorPos = count.wrapping_sub(1);
                }
                if l.cursorPos >= l.startPos.wrapping_add(viewmax) {
                    l.startPos = l.cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                }
                return (qtrue, LbTail::Select);
            } else {
                l.startPos = l.startPos.wrapping_add(1);
                if l.startPos > max {
                    l.startPos = max;
                }
            }
            return (qtrue, LbTail::Nothing);
        }
    }
    // mouse hit
    if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int {
        if flags & WINDOW_LB_LEFTARROW != 0 {
            l.startPos = l.startPos.wrapping_sub(1);
            if l.startPos < 0 {
                l.startPos = 0;
            }
        } else if flags & WINDOW_LB_RIGHTARROW != 0 {
            // one down
            l.startPos = l.startPos.wrapping_add(1);
            if l.startPos > max {
                l.startPos = max;
            }
        } else if flags & WINDOW_LB_PGUP != 0 {
            // page up
            l.startPos = l.startPos.wrapping_sub(viewmax);
            if l.startPos < 0 {
                l.startPos = 0;
            }
        } else if flags & WINDOW_LB_PGDN != 0 {
            // page down
            l.startPos = l.startPos.wrapping_add(viewmax);
            if l.startPos > max {
                l.startPos = max;
            }
        } else if flags & WINDOW_LB_THUMB != 0 {
            // Display_SetCaptureItem(item);
        } else {
            // select an item
            return (qtrue, LbTail::Click);
        }
        return (qtrue, LbTail::Nothing);
    }
    if key == K_HOME as c_int || key == K_KP_HOME as c_int {
        // home
        l.startPos = 0;
        return (qtrue, LbTail::Nothing);
    }
    if key == K_END as c_int || key == K_KP_END as c_int {
        // end
        l.startPos = max;
        return (qtrue, LbTail::Nothing);
    }
    if key == K_PGUP as c_int || key == K_KP_PGUP as c_int {
        // page up
        if l.notselectable == 0 {
            l.cursorPos = l.cursorPos.wrapping_sub(viewmax);
            if l.cursorPos < 0 {
                l.cursorPos = 0;
            }
            if l.cursorPos < l.startPos {
                l.startPos = l.cursorPos;
            }
            if l.cursorPos >= l.startPos.wrapping_add(viewmax) {
                l.startPos = l.cursorPos.wrapping_sub(viewmax).wrapping_add(1);
            }
            return (qtrue, LbTail::Select);
        } else {
            l.startPos = l.startPos.wrapping_sub(viewmax);
            if l.startPos < 0 {
                l.startPos = 0;
            }
        }
        return (qtrue, LbTail::Nothing);
    }
    if key == K_PGDN as c_int || key == K_KP_PGDN as c_int {
        // page down
        if l.notselectable == 0 {
            l.cursorPos = l.cursorPos.wrapping_add(viewmax);
            if l.cursorPos < l.startPos {
                l.startPos = l.cursorPos;
            }
            if l.cursorPos >= count {
                l.cursorPos = count.wrapping_sub(1);
            }
            if l.cursorPos >= l.startPos.wrapping_add(viewmax) {
                l.startPos = l.cursorPos.wrapping_sub(viewmax).wrapping_add(1);
            }
            return (qtrue, LbTail::Select);
        } else {
            l.startPos = l.startPos.wrapping_add(viewmax);
            if l.startPos > max {
                l.startPos = max;
            }
        }
        return (qtrue, LbTail::Nothing);
    }
    (qfalse, LbTail::Nothing)
}

pub fn Item_ListBox_HandleKey(
    dc: &mut dyn UiHost,
    item: ItemRef,
    key: c_int,
    _down: qboolean,
    force: qboolean,
) -> qboolean {
    let special = dc.sh().item(item).special;
    let count: c_int = dc.feederCount(special);

    let (rect, flags) = {
        let it = dc.sh().item(item);
        (it.window.rect, it.window.flags)
    };
    let (cx, cy) = pb_cursor(dc);
    if force != 0 || (Rect_ContainsPoint(&rect, cx, cy) != 0 && flags & WINDOW_HASFOCUS != 0) {
        let max = Item_ListBox_MaxScroll(dc, item);
        let mut l = pb_lb(dc, item);
        let (r, tail) = pb_lb_keys(&mut l, rect, flags, key, count, max);
        pb_set_lb(dc, item, &l);
        match tail {
            LbTail::Nothing => {}
            LbTail::Select => {
                dc.sh().item_mut(item).cursorPos = l.cursorPos;
                dc.feederSelection(special, l.cursorPos);
            }
            LbTail::Click => {
                let rt = pb_rt(dc);
                if rt < dc.sh().lastListBoxClickTime && l.doubleClick.is_some() {
                    pb_run(dc, item, l.doubleClick);
                }
                dc.sh().lastListBoxClickTime = rt.wrapping_add(DOUBLE_CLICK_DELAY);
                let cursorPos = pb_lb(dc, item).cursorPos;
                if dc.sh().item(item).cursorPos != cursorPos {
                    dc.sh().item_mut(item).cursorPos = cursorPos;
                    dc.feederSelection(special, cursorPos);
                }
            }
        }
        return r;
    }
    qfalse
}

pub fn Item_YesNo_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int) -> qboolean {
    let (rect, flags, cvar) = {
        let it = dc.sh().item(item);
        (it.window.rect, it.window.flags, it.cvar)
    };
    let (cx, cy) = pb_cursor(dc);
    if Rect_ContainsPoint(&rect, cx, cy) != 0 && flags & WINDOW_HASFOCUS != 0 && cvar.is_some() {
        if key == K_MOUSE1 as c_int || key == K_ENTER as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
            let cvar = pb_cs0(dc, cvar);
            let v = dc.getCVarValue(&cvar);
            dc.setCVar(&cvar, &va!(c"%i", (v == 0.0) as c_int));
            return qtrue;
        }
    }

    qfalse
}

pub fn Item_Multi_CountSettings(dc: &mut dyn UiHost, item: ItemRef) -> c_int {
    match pb_multi(dc, item) {
        Some(m) => m.count,
        None => 0,
    }
}

pub fn Item_Multi_FindCvarByValue(dc: &mut dyn UiHost, item: ItemRef) -> c_int {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut value: f32 = 0.0;
    if let Some(m) = pb_multi(dc, item) {
        let cvar = dc.sh().item(item).cvar;
        let cvar = pb_cs0(dc, cvar);
        if m.strDef != 0 {
            dc.getCVarString(&cvar, &mut buff);
        } else {
            value = dc.getCVarValue(&cvar);
        }
        let mut i: c_int = 0;
        while i < m.count {
            if m.strDef != 0 {
                // (Q_stricmp against a NULL string is -1)
                if let Some(s) = m.cvarStr.get(i as usize).copied().flatten() {
                    if Q_stricmp(&q3core::cstr_raw::cstr(&buff), dc.sh().str(s)) == 0 {
                        return i;
                    }
                }
            } else if m.cvarValue.get(i as usize).copied() == Some(value) {
                return i;
            }
            i += 1;
        }
    }
    0
}

pub fn Item_Multi_Setting(dc: &mut dyn UiHost, item: ItemRef) -> Option<PStr> {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut value: f32 = 0.0;
    if let Some(m) = pb_multi(dc, item) {
        let cvar = dc.sh().item(item).cvar;
        let cvar = pb_cs0(dc, cvar);
        if m.strDef != 0 {
            dc.getCVarString(&cvar, &mut buff);
        } else {
            value = dc.getCVarValue(&cvar);
        }
        let mut i: c_int = 0;
        while i < m.count {
            if m.strDef != 0 {
                if let Some(s) = m.cvarStr.get(i as usize).copied().flatten() {
                    if Q_stricmp(&q3core::cstr_raw::cstr(&buff), dc.sh().str(s)) == 0 {
                        return m.cvarList.get(i as usize).copied().flatten();
                    }
                }
            } else if m.cvarValue.get(i as usize).copied() == Some(value) {
                return m.cvarList.get(i as usize).copied().flatten();
            }
            i += 1;
        }
    }
    Some(PStr::EMPTY)
}

pub fn Item_Multi_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int) -> qboolean {
    if let Some(m) = pb_multi(dc, item) {
        let (rect, flags, cvar) = {
            let it = dc.sh().item(item);
            (it.window.rect, it.window.flags, it.cvar)
        };
        let (cx, cy) = pb_cursor(dc);
        if Rect_ContainsPoint(&rect, cx, cy) != 0 && flags & WINDOW_HASFOCUS != 0 && cvar.is_some() {
            if key == K_MOUSE1 as c_int || key == K_ENTER as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
                let mut current: c_int = Item_Multi_FindCvarByValue(dc, item).wrapping_add(1);
                let max: c_int = Item_Multi_CountSettings(dc, item);
                if current < 0 || current >= max {
                    current = 0;
                }
                let cvar = pb_cs0(dc, cvar);
                if m.strDef != 0 {
                    let s = pb_cs0(dc, m.cvarStr.get(current as usize).copied().flatten());
                    dc.setCVar(&cvar, &s);
                } else {
                    let value: f32 = m.cvarValue.get(current as usize).copied().unwrap_or(0.0);
                    if pb_ftoi(value) as f32 == value {
                        dc.setCVar(&cvar, &va!(c"%i", pb_ftoi(value)));
                    } else {
                        dc.setCVar(&cvar, &va!(c"%f", value as f64));
                    }
                }
                return qtrue;
            }
        }
    }
    qfalse
}

/// Stores the text field's cursor and edit field data (Item_TextField_HandleKey)
fn pb_tf_store(dc: &mut dyn UiHost, item: ItemRef, cursorPos: c_int, e: &editFieldDef_t) {
    dc.sh().item_mut(item).cursorPos = cursorPos;
    pb_set_ef(dc, item, e);
}

pub fn Item_TextField_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int) -> qboolean {
    let mut cursorPos = dc.sh().item(item).cursorPos;
    let mut e = pb_ef(dc, item).unwrap_or_default();
    let r = pb_tf_key(dc, item, key, &mut cursorPos, &mut e);
    pb_tf_store(dc, item, cursorPos, &e);
    r
}

/// Item_TextField_HandleKey with the item's cursorPos and edit field data
/// as `cp` and `editPtr` (stored by the caller)
fn pb_tf_key(dc: &mut dyn UiHost, item: ItemRef, mut key: c_int, cp: &mut c_int, editPtr: &mut editFieldDef_t) -> qboolean {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut len: c_int;

    let (cvar, type_) = {
        let it = dc.sh().item(item);
        (it.cvar, it.type_)
    };
    if cvar.is_some() {
        let cvar = pb_cs0(dc, cvar);
        // (buff is zeroed above: the C's memset)
        dc.getCVarString(&cvar, &mut buff);
        len = pb_strlen(&buff) as c_int;
        if editPtr.maxChars != 0 && len > editPtr.maxChars {
            len = editPtr.maxChars;
        }
        if key & K_CHAR_FLAG != 0 {
            key &= !K_CHAR_FLAG;

            if key == (b'h' - b'a' + 1) as c_int {
                // ctrl-h is backspace
                if *cp > 0 {
                    let n = len.wrapping_add(1).wrapping_sub(*cp);
                    // Found in the C: a cursorPos past len + 1 makes the
                    // length negative (a huge size_t); the move is skipped.
                    if n >= 0 {
                        buff.copy_within(*cp as usize..*cp as usize + n as usize, *cp as usize - 1);
                    }
                    *cp -= 1;
                    if *cp < editPtr.paintOffset {
                        editPtr.paintOffset = editPtr.paintOffset.wrapping_sub(1);
                    }
                }
                dc.setCVar(&cvar, &q3core::cstr_raw::cstr(&buff));
                return qtrue;
            }

            //
            // ignore any non printable chars
            //
            if key < 32 {
                return qtrue;
            }

            if type_ == ITEM_TYPE_NUMERICFIELD {
                if key < b'0' as c_int || key > b'9' as c_int {
                    return qfalse;
                }
            }

            if dc.getOverstrikeMode() == 0 {
                if (len == MAX_EDITFIELD - 1) || (editPtr.maxChars != 0 && len >= editPtr.maxChars) {
                    return qtrue;
                }
                let n = len.wrapping_add(1).wrapping_sub(*cp);
                // Found in the C: a cursorPos past len + 1 (or negative)
                // gives a bad length or start, and a 1023-character cvar
                // moves its NUL past buff; the move is skipped then.
                if n >= 0 && *cp >= 0 && len < 1023 {
                    buff.copy_within(*cp as usize..*cp as usize + n as usize, *cp as usize + 1);
                }
            } else if editPtr.maxChars != 0 && *cp >= editPtr.maxChars {
                return qtrue;
            }

            // Found in the C: a cursorPos outside buff writes outside it;
            // the write is skipped then.
            if *cp >= 0 && *cp < 1024 {
                buff[*cp as usize] = key as c_char;
            }

            dc.setCVar(&cvar, &q3core::cstr_raw::cstr(&buff));

            if *cp < len.wrapping_add(1) {
                *cp += 1;
                if editPtr.maxPaintChars != 0 && *cp > editPtr.maxPaintChars {
                    editPtr.paintOffset = editPtr.paintOffset.wrapping_add(1);
                }
            }
        } else {
            if key == K_DEL as c_int || key == K_KP_DEL as c_int {
                if *cp < len {
                    // Found in the C: a negative cursorPos moves from
                    // before buff; the move is skipped then.
                    if *cp >= 0 {
                        buff.copy_within(*cp as usize + 1..*cp as usize + 1 + (len - *cp) as usize, *cp as usize);
                    }
                    dc.setCVar(&cvar, &q3core::cstr_raw::cstr(&buff));
                }
                return qtrue;
            }

            if key == K_RIGHTARROW as c_int || key == K_KP_RIGHTARROW as c_int {
                if editPtr.maxPaintChars != 0 && *cp >= editPtr.maxPaintChars && *cp < len {
                    *cp += 1;
                    editPtr.paintOffset = editPtr.paintOffset.wrapping_add(1);
                    return qtrue;
                }
                if *cp < len {
                    *cp += 1;
                }
                return qtrue;
            }

            if key == K_LEFTARROW as c_int || key == K_KP_LEFTARROW as c_int {
                if *cp > 0 {
                    *cp -= 1;
                }
                if *cp < editPtr.paintOffset {
                    editPtr.paintOffset = editPtr.paintOffset.wrapping_sub(1);
                }
                return qtrue;
            }

            if key == K_HOME as c_int || key == K_KP_HOME as c_int {
                // || ( tolower(key) == 'a' && trap_Key_IsDown( K_CTRL ) ) ) {
                *cp = 0;
                editPtr.paintOffset = 0;
                return qtrue;
            }

            if key == K_END as c_int || key == K_KP_END as c_int {
                // ( tolower(key) == 'e' && trap_Key_IsDown( K_CTRL ) ) ) {
                *cp = len;
                if *cp > editPtr.maxPaintChars {
                    editPtr.paintOffset = len.wrapping_sub(editPtr.maxPaintChars);
                }
                return qtrue;
            }

            if key == K_INS as c_int || key == K_KP_INS as c_int {
                let o = dc.getOverstrikeMode();
                dc.setOverstrikeMode((o == 0) as qboolean);
                return qtrue;
            }
        }

        if key == K_TAB as c_int || key == K_DOWNARROW as c_int || key == K_KP_DOWNARROW as c_int {
            pb_tf_store(dc, item, *cp, editPtr);
            let newItem = Menu_SetNextCursorItem(dc, item.menu());
            if let Some(newItem) = newItem {
                let t = dc.sh().item(newItem).type_;
                if t == ITEM_TYPE_EDITFIELD || t == ITEM_TYPE_NUMERICFIELD {
                    dc.sh().g_editItem = Some(newItem);
                }
            }
        }

        if key == K_UPARROW as c_int || key == K_KP_UPARROW as c_int {
            pb_tf_store(dc, item, *cp, editPtr);
            let newItem = Menu_SetPrevCursorItem(dc, item.menu());
            if let Some(newItem) = newItem {
                let t = dc.sh().item(newItem).type_;
                if t == ITEM_TYPE_EDITFIELD || t == ITEM_TYPE_NUMERICFIELD {
                    dc.sh().g_editItem = Some(newItem);
                }
            }
        }

        if key == K_ENTER as c_int || key == K_KP_ENTER as c_int || key == K_ESCAPE as c_int {
            return qfalse;
        }

        return qtrue;
    }
    qfalse
}

fn Scroll_ListBox_AutoFunc(dc: &mut dyn UiHost) {
    // (the C's captureData is &scrollInfo)
    let Some(sitem) = dc.sh().scrollInfo.item else {
        return;
    };
    if pb_rt(dc) > dc.sh().scrollInfo.nextScrollTime {
        // need to scroll which is done by simulating a click to the item
        // this is done a bit sideways as the autoscroll "knows" that the item is a listbox
        // so it calls it directly
        let key = dc.sh().scrollInfo.scrollKey;
        Item_ListBox_HandleKey(dc, sitem, key, qtrue, qfalse);
        let rt = pb_rt(dc);
        let si = &mut dc.sh().scrollInfo;
        si.nextScrollTime = rt.wrapping_add(si.adjustValue);
    }

    let rt = pb_rt(dc);
    let si = &mut dc.sh().scrollInfo;
    if rt > si.nextAdjustTime {
        si.nextAdjustTime = rt.wrapping_add(SCROLL_TIME_ADJUST);
        if si.adjustValue > SCROLL_TIME_FLOOR {
            si.adjustValue = si.adjustValue.wrapping_sub(SCROLL_TIME_ADJUSTOFFSET);
        }
    }
}

fn Scroll_ListBox_ThumbFunc(dc: &mut dyn UiHost) {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut pos: c_int;
    let max: c_int;

    let Some(sitem) = dc.sh().scrollInfo.item else {
        return;
    };
    let (flags, srect) = {
        let it = dc.sh().item(sitem);
        (it.window.flags, it.window.rect)
    };
    let (cx, cy) = pb_cursor(dc);
    if flags & WINDOW_HORIZONTAL != 0 {
        if cx == dc.sh().scrollInfo.xStart {
            return;
        }
        r.x = srect.x + SCROLLBAR_SIZE + 1.0;
        r.y = (srect.y + srect.h) - SCROLLBAR_SIZE - 1.0;
        r.h = SCROLLBAR_SIZE as f32;
        r.w = srect.w - (SCROLLBAR_SIZE * 2.0) - 2.0;
        max = Item_ListBox_MaxScroll(dc, sitem);
        //
        pos = pb_ftoi(((cx - r.x) - SCROLLBAR_SIZE / 2.0) * max as f32 / (r.w - SCROLLBAR_SIZE));
        if pos < 0 {
            pos = 0;
        } else if pos > max {
            pos = max;
        }
        let mut l = pb_lb(dc, sitem);
        l.startPos = pos;
        pb_set_lb(dc, sitem, &l);
        dc.sh().scrollInfo.xStart = cx;
    } else if cy != dc.sh().scrollInfo.yStart {
        r.x = (srect.x + srect.w) - SCROLLBAR_SIZE - 1.0;
        r.y = srect.y + SCROLLBAR_SIZE + 1.0;
        r.h = srect.h - (SCROLLBAR_SIZE * 2.0) - 2.0;
        r.w = SCROLLBAR_SIZE as f32;
        max = Item_ListBox_MaxScroll(dc, sitem);
        //
        pos = pb_ftoi(((cy - r.y) - SCROLLBAR_SIZE / 2.0) * max as f32 / (r.h - SCROLLBAR_SIZE));
        if pos < 0 {
            pos = 0;
        } else if pos > max {
            pos = max;
        }
        let mut l = pb_lb(dc, sitem);
        l.startPos = pos;
        pb_set_lb(dc, sitem, &l);
        dc.sh().scrollInfo.yStart = cy;
    }

    if pb_rt(dc) > dc.sh().scrollInfo.nextScrollTime {
        // need to scroll which is done by simulating a click to the item
        // this is done a bit sideways as the autoscroll "knows" that the item is a listbox
        // so it calls it directly
        let key = dc.sh().scrollInfo.scrollKey;
        Item_ListBox_HandleKey(dc, sitem, key, qtrue, qfalse);
        let rt = pb_rt(dc);
        let si = &mut dc.sh().scrollInfo;
        si.nextScrollTime = rt.wrapping_add(si.adjustValue);
    }

    let rt = pb_rt(dc);
    let si = &mut dc.sh().scrollInfo;
    if rt > si.nextAdjustTime {
        si.nextAdjustTime = rt.wrapping_add(SCROLL_TIME_ADJUST);
        if si.adjustValue > SCROLL_TIME_FLOOR {
            si.adjustValue = si.adjustValue.wrapping_sub(SCROLL_TIME_ADJUSTOFFSET);
        }
    }
}

fn Scroll_Slider_ThumbFunc(dc: &mut dyn UiHost) {
    let x: f32;
    let mut value: f32;
    let mut cursorx: f32;
    let Some(sitem) = dc.sh().scrollInfo.item else {
        return;
    };
    let editDef = pb_ef(dc, sitem).unwrap_or_default();

    let (hasText, textRect, rect, cvar) = {
        let it = dc.sh().item(sitem);
        (it.text.is_some(), it.textRect, it.window.rect, it.cvar)
    };
    if hasText {
        x = textRect.x + textRect.w + 8.0;
    } else {
        x = rect.x;
    }

    cursorx = pb_cursor(dc).0;

    if cursorx < x {
        cursorx = x;
    } else if cursorx > x + SLIDER_WIDTH {
        cursorx = x + SLIDER_WIDTH;
    }
    value = cursorx - x;
    value = value / SLIDER_WIDTH;
    value *= editDef.maxVal - editDef.minVal;
    value += editDef.minVal;
    let cvar = pb_cs0(dc, cvar);
    dc.setCVar(&cvar, &va!(c"%f", value as f64));
}

pub fn Item_StartCapture(dc: &mut dyn UiHost, item: ItemRef, key: c_int) {
    let flags: c_int;
    let type_ = dc.sh().item(item).type_;
    match type_ {
        // (edit fields fall through to the list box case, as in the C)
        ITEM_TYPE_EDITFIELD | ITEM_TYPE_NUMERICFIELD | ITEM_TYPE_LISTBOX => {
            let (cx, cy) = pb_cursor(dc);
            flags = Item_ListBox_OverLB(dc, item, cx, cy);
            let rt = pb_rt(dc);
            let s = dc.sh();
            if flags & (WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW) != 0 {
                s.scrollInfo.nextScrollTime = rt.wrapping_add(SCROLL_TIME_START);
                s.scrollInfo.nextAdjustTime = rt.wrapping_add(SCROLL_TIME_ADJUST);
                s.scrollInfo.adjustValue = SCROLL_TIME_START;
                s.scrollInfo.scrollKey = key;
                s.scrollInfo.scrollDir = if flags & WINDOW_LB_LEFTARROW != 0 { qtrue } else { qfalse };
                s.scrollInfo.item = Some(item);
                s.captureFunc = Some(Scroll_ListBox_AutoFunc);
                s.itemCapture = Some(item);
            } else if flags & WINDOW_LB_THUMB != 0 {
                s.scrollInfo.scrollKey = key;
                s.scrollInfo.item = Some(item);
                s.scrollInfo.xStart = s.DC.cursorx as f32;
                s.scrollInfo.yStart = s.DC.cursory as f32;
                s.captureFunc = Some(Scroll_ListBox_ThumbFunc);
                s.itemCapture = Some(item);
            }
        }
        ITEM_TYPE_SLIDER => {
            let (cx, cy) = pb_cursor(dc);
            flags = Item_Slider_OverSlider(dc, item, cx, cy);
            if flags & WINDOW_LB_THUMB != 0 {
                let s = dc.sh();
                s.scrollInfo.scrollKey = key;
                s.scrollInfo.item = Some(item);
                s.scrollInfo.xStart = s.DC.cursorx as f32;
                s.scrollInfo.yStart = s.DC.cursory as f32;
                s.captureFunc = Some(Scroll_Slider_ThumbFunc);
                s.itemCapture = Some(item);
            }
        }
        _ => {}
    }
}

pub fn Item_StopCapture(_dc: &mut dyn UiHost, _item: ItemRef) {}

pub fn Item_Slider_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int, _down: qboolean) -> qboolean {
    let x: f32;
    let mut value: f32;
    let width: f32;
    let work: f32;

    //DC->Print("slider handle key\n");
    let (rect, flags, cvar) = {
        let it = dc.sh().item(item);
        (it.window.rect, it.window.flags, it.cvar)
    };
    let (cx, cy) = pb_cursor(dc);
    if flags & WINDOW_HASFOCUS != 0 && cvar.is_some() && Rect_ContainsPoint(&rect, cx, cy) != 0 {
        if key == K_MOUSE1 as c_int || key == K_ENTER as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
            if let Some(editDef) = pb_ef(dc, item) {
                let mut testRect: rectDef_t;
                width = SLIDER_WIDTH as f32;
                let (hasText, textRect) = {
                    let it = dc.sh().item(item);
                    (it.text.is_some(), it.textRect)
                };
                if hasText {
                    x = textRect.x + textRect.w + 8.0;
                } else {
                    x = rect.x;
                }

                testRect = rect;
                testRect.x = x;
                value = SLIDER_THUMB_WIDTH as f32 / 2.0;
                testRect.x -= value;
                //DC->Print("slider x: %f\n", testRect.x);
                testRect.w = SLIDER_WIDTH + (SLIDER_THUMB_WIDTH / 2.0);
                //DC->Print("slider w: %f\n", testRect.w);
                if Rect_ContainsPoint(&testRect, cx, cy) != 0 {
                    work = cx - x;
                    value = work / width;
                    value *= editDef.maxVal - editDef.minVal;
                    // vm fuckage
                    // value = (((float)(DC->cursorx - x)/ SLIDER_WIDTH) * (editDef->maxVal - editDef->minVal));
                    value += editDef.minVal;
                    let cvar = pb_cs0(dc, cvar);
                    dc.setCVar(&cvar, &va!(c"%f", value as f64));
                    return qtrue;
                }
            }
        }
    }
    dc.Print(c"slider handle key exit\n");
    qfalse
}

pub fn Item_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int, down: qboolean) -> qboolean {
    if let Some(captured) = dc.sh().itemCapture {
        Item_StopCapture(dc, captured);
        let s = dc.sh();
        s.itemCapture = None;
        s.captureFunc = None;
    } else {
        // bk001206 - parentheses
        if down != 0 && (key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int) {
            Item_StartCapture(dc, item, key);
        }
    }

    if down == 0 {
        return qfalse;
    }

    let type_ = dc.sh().item(item).type_;
    match type_ {
        ITEM_TYPE_BUTTON => qfalse,
        ITEM_TYPE_RADIOBUTTON => qfalse,
        ITEM_TYPE_CHECKBOX => qfalse,
        ITEM_TYPE_EDITFIELD | ITEM_TYPE_NUMERICFIELD => {
            //return Item_TextField_HandleKey(item, key);
            qfalse
        }
        ITEM_TYPE_COMBO => qfalse,
        ITEM_TYPE_LISTBOX => Item_ListBox_HandleKey(dc, item, key, down, qfalse),
        ITEM_TYPE_YESNO => Item_YesNo_HandleKey(dc, item, key),
        ITEM_TYPE_MULTI => Item_Multi_HandleKey(dc, item, key),
        ITEM_TYPE_OWNERDRAW => Item_OwnerDraw_HandleKey(dc, item, key),
        ITEM_TYPE_BIND => Item_Bind_HandleKey(dc, item, key, down),
        ITEM_TYPE_SLIDER => Item_Slider_HandleKey(dc, item, key, down),
        //case ITEM_TYPE_IMAGE:
        //  Item_Image_Paint(item);
        //  break;
        _ => qfalse,
    }

    //return qfalse;
}

pub fn Item_Action(dc: &mut dyn UiHost, item: ItemRef) {
    let s = dc.sh().item(item).action;
    pb_run(dc, item, s);
}

pub fn Menu_SetPrevCursorItem(dc: &mut dyn UiHost, menu: MenuRef) -> Option<ItemRef> {
    let mut wrapped: qboolean = qfalse;
    let oldCursor: c_int = dc.sh().menu(menu).cursorItem;

    if dc.sh().menu(menu).cursorItem < 0 {
        let m = dc.sh().menu_mut(menu);
        m.cursorItem = m.itemCount.wrapping_sub(1);
        wrapped = qtrue;
    }

    while dc.sh().menu(menu).cursorItem > -1 {
        let m = dc.sh().menu_mut(menu);
        m.cursorItem -= 1;
        if m.cursorItem < 0 && wrapped == 0 {
            wrapped = qtrue;
            m.cursorItem = m.itemCount.wrapping_sub(1);
        }

        // Found in the C: once wrapped this reads menu->items[-1]; no item
        // here.
        let cursorItem = dc.sh().menu(menu).cursorItem;
        if let Some(it) = pb_slot(dc, menu, cursorItem) {
            let (cx, cy) = pb_cursor(dc);
            if Item_SetFocus(dc, it, cx, cy) != 0 {
                let r = dc.sh().item(it).window.rect;
                Menu_HandleMouseMove(dc, menu, r.x + 1.0, r.y + 1.0);
                let cursorItem = dc.sh().menu(menu).cursorItem;
                return pb_slot(dc, menu, cursorItem);
            }
        }
    }
    dc.sh().menu_mut(menu).cursorItem = oldCursor;
    None
}

pub fn Menu_SetNextCursorItem(dc: &mut dyn UiHost, menu: MenuRef) -> Option<ItemRef> {
    let mut wrapped: qboolean = qfalse;
    let oldCursor: c_int = dc.sh().menu(menu).cursorItem;

    if dc.sh().menu(menu).cursorItem == -1 {
        dc.sh().menu_mut(menu).cursorItem = 0;
        wrapped = qtrue;
    }

    while dc.sh().menu(menu).cursorItem < dc.sh().menu(menu).itemCount {
        let m = dc.sh().menu_mut(menu);
        m.cursorItem += 1;
        if m.cursorItem >= m.itemCount && wrapped == 0 {
            wrapped = qtrue;
            m.cursorItem = 0;
        }
        // Found in the C: once wrapped this reads menu->items[itemCount]
        // (past the array when itemCount is MAX_MENUITEMS); no item here.
        let cursorItem = dc.sh().menu(menu).cursorItem;
        if let Some(it) = pb_slot(dc, menu, cursorItem) {
            let (cx, cy) = pb_cursor(dc);
            if Item_SetFocus(dc, it, cx, cy) != 0 {
                let r = dc.sh().item(it).window.rect;
                Menu_HandleMouseMove(dc, menu, r.x + 1.0, r.y + 1.0);
                let cursorItem = dc.sh().menu(menu).cursorItem;
                return pb_slot(dc, menu, cursorItem);
            }
        }
    }

    dc.sh().menu_mut(menu).cursorItem = oldCursor;
    None
}

fn Window_CloseCinematic(dc: &mut dyn UiHost, window: WinRef) {
    let (style, cinematic) = {
        let w = pb_win(dc, window);
        (w.style, w.cinematic)
    };
    if style == WINDOW_STYLE_CINEMATIC && cinematic >= 0 {
        dc.stopCinematic(cinematic);
        pb_win(dc, window).cinematic = -1;
    }
}

fn Menu_CloseCinematics(dc: &mut dyn UiHost, menu: MenuRef) {
    let mut i: c_int;
    Window_CloseCinematic(dc, WinRef::Menu(menu));
    i = 0;
    while i < dc.sh().menu(menu).itemCount {
        if let Some(it) = pb_slot(dc, menu, i) {
            Window_CloseCinematic(dc, WinRef::Item(it));
            let (type_, ownerDraw) = {
                let it = dc.sh().item(it);
                (it.type_, it.window.ownerDraw)
            };
            if type_ == ITEM_TYPE_OWNERDRAW {
                dc.stopCinematic(0i32.wrapping_sub(ownerDraw));
            }
        }
        i += 1;
    }
}

fn Display_CloseCinematics(dc: &mut dyn UiHost) {
    let mut i: c_int = 0;
    while i < dc.sh().menuCount {
        Menu_CloseCinematics(dc, i as MenuRef);
        i += 1;
    }
}

pub fn Menus_Activate(dc: &mut dyn UiHost, menu: MenuRef) {
    let (onOpen, soundName) = {
        let m = dc.sh().menu_mut(menu);
        m.window.flags |= WINDOW_HASFOCUS | WINDOW_VISIBLE;
        (m.onOpen, m.soundName)
    };
    if onOpen.is_some() {
        // Found in the C: only item.parent is set on this stack item; the
        // rest is zeroed here.
        let item = pb_stack(dc, menu);
        pb_run(dc, item, onOpen);
    }

    let soundName = pb_cs0(dc, soundName);
    if !soundName.is_empty() {
        //		DC->stopBackgroundTrack();					// you don't want to do this since it will reset s_rawend
        dc.startBackgroundTrack(&soundName, &soundName);
    }

    Display_CloseCinematics(dc);
}

pub fn Display_VisibleMenuCount(dc: &mut dyn UiHost) -> c_int {
    let mut i: c_int = 0;
    let mut count: c_int = 0;
    while i < dc.sh().menuCount {
        if dc.sh().menu(i as MenuRef).window.flags & (WINDOW_FORCED | WINDOW_VISIBLE) != 0 {
            count += 1;
        }
        i += 1;
    }
    count
}

pub fn Menus_HandleOOBClick(dc: &mut dyn UiHost, menu: MenuRef, key: c_int, down: qboolean) {
    let mut i: c_int;
    // basically the behaviour we are looking for is if there are windows in the stack.. see if
    // the cursor is within any of them.. if not close them otherwise activate them and pass the
    // key on.. force a mouse move to activate focus and script stuff
    if down != 0 && dc.sh().menu(menu).window.flags & WINDOW_OOB_CLICK != 0 {
        Menu_RunCloseScript(dc, menu);
        dc.sh().menu_mut(menu).window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
    }

    i = 0;
    while i < dc.sh().menuCount {
        let (cx, cy) = pb_cursor(dc);
        if Menu_OverActiveItem(dc, i as MenuRef, cx, cy) != 0 {
            Menu_RunCloseScript(dc, menu);
            dc.sh().menu_mut(menu).window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
            Menus_Activate(dc, i as MenuRef);
            let (cx, cy) = pb_cursor(dc);
            Menu_HandleMouseMove(dc, i as MenuRef, cx, cy);
            Menu_HandleKey(dc, i as MenuRef, key, down);
        }
        i += 1;
    }

    if Display_VisibleMenuCount(dc) == 0 {
        dc.Pause(qfalse);
    }
    Display_CloseCinematics(dc);
}

fn Item_CorrectedTextRect(dc: &mut dyn UiHost, item: ItemRef) -> rectDef_t {
    let mut rect = dc.sh().item(item).textRect;
    if rect.w != 0.0 {
        rect.y -= rect.h;
    }
    rect
}

pub fn Menu_HandleKey(dc: &mut dyn UiHost, menu: MenuRef, key: c_int, down: qboolean) {
    let mut i: c_int;
    let mut item: Option<ItemRef> = None;

    if dc.sh().g_waitingForKey != 0 && down != 0 {
        if let Some(bindItem) = dc.sh().g_bindItem {
            Item_Bind_HandleKey(dc, bindItem, key, down);
        }
        return;
    }

    if dc.sh().g_editingField != 0 && down != 0 {
        let handled = match dc.sh().g_editItem {
            Some(editItem) => Item_TextField_HandleKey(dc, editItem, key),
            None => qfalse,
        };
        if handled == 0 {
            let s = dc.sh();
            s.g_editingField = qfalse;
            s.g_editItem = None;
            return;
        } else if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
            let s = dc.sh();
            s.g_editingField = qfalse;
            s.g_editItem = None;
            let (cx, cy) = (s.DC.cursorx, s.DC.cursory);
            Display_MouseMove(dc, Idx::NONE, cx, cy);
        } else if key == K_TAB as c_int || key == K_UPARROW as c_int || key == K_DOWNARROW as c_int {
            return;
        }
    }

    // see if the mouse is within the window bounds and if so is this a mouse click
    let (cx, cy) = pb_cursor(dc);
    let (mflags, mrect) = {
        let m = dc.sh().menu(menu);
        (m.window.flags, m.window.rect)
    };
    if down != 0 && mflags & WINDOW_POPUP == 0 && Rect_ContainsPoint(&mrect, cx, cy) == 0 {
        // bk001206 - parentheses
        if dc.sh().inHandleKey == 0 && (key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int) {
            dc.sh().inHandleKey = qtrue;
            Menus_HandleOOBClick(dc, menu, key, down);
            dc.sh().inHandleKey = qfalse;
            return;
        }
    }

    // get the item with focus
    i = 0;
    while i < dc.sh().menu(menu).itemCount {
        if let Some(it) = pb_slot(dc, menu, i) {
            if dc.sh().item(it).window.flags & WINDOW_HASFOCUS != 0 {
                item = Some(it);
            }
        }
        i += 1;
    }

    if let Some(item) = item {
        if Item_HandleKey(dc, item, key, down) != 0 {
            Item_Action(dc, item);
            return;
        }
    }

    if down == 0 {
        return;
    }

    // default handling
    match key as keyNum_t {
        K_F11 => {
            if dc.getCVarValue(c"developer") != 0.0 {
                dc.sh().debugMode ^= 1;
            }
        }

        K_F12 => {
            if dc.getCVarValue(c"developer") != 0.0 {
                dc.executeText(EXEC_APPEND as c_int, c"screenshot\n");
            }
        }
        K_KP_UPARROW | K_UPARROW => {
            Menu_SetPrevCursorItem(dc, menu);
        }

        K_ESCAPE => {
            let onESC = dc.sh().menu(menu).onESC;
            if dc.sh().g_waitingForKey == 0 && onESC.is_some() {
                // Found in the C: only it.parent is set on this stack
                // item; the rest is zeroed here.
                let it = pb_stack(dc, menu);
                pb_run(dc, it, onESC);
            }
        }
        K_TAB | K_KP_DOWNARROW | K_DOWNARROW => {
            Menu_SetNextCursorItem(dc, menu);
        }

        K_MOUSE1 | K_MOUSE2 => {
            if let Some(item) = item {
                let (type_, rect) = {
                    let it = dc.sh().item(item);
                    (it.type_, it.window.rect)
                };
                let (cx, cy) = pb_cursor(dc);
                if type_ == ITEM_TYPE_TEXT {
                    let r = Item_CorrectedTextRect(dc, item);
                    if Rect_ContainsPoint(&r, cx, cy) != 0 {
                        Item_Action(dc, item);
                    }
                } else if type_ == ITEM_TYPE_EDITFIELD || type_ == ITEM_TYPE_NUMERICFIELD {
                    if Rect_ContainsPoint(&rect, cx, cy) != 0 {
                        dc.sh().item_mut(item).cursorPos = 0;
                        dc.sh().g_editingField = qtrue;
                        dc.sh().g_editItem = Some(item);
                        dc.setOverstrikeMode(qtrue);
                    }
                } else if Rect_ContainsPoint(&rect, cx, cy) != 0 {
                    Item_Action(dc, item);
                }
            }
        }

        K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 | K_AUX1 | K_AUX2 | K_AUX3 | K_AUX4 | K_AUX5 | K_AUX6 | K_AUX7
        | K_AUX8 | K_AUX9 | K_AUX10 | K_AUX11 | K_AUX12 | K_AUX13 | K_AUX14 | K_AUX15 | K_AUX16 => {}
        K_KP_ENTER | K_ENTER => {
            if let Some(item) = item {
                let type_ = dc.sh().item(item).type_;
                if type_ == ITEM_TYPE_EDITFIELD || type_ == ITEM_TYPE_NUMERICFIELD {
                    dc.sh().item_mut(item).cursorPos = 0;
                    dc.sh().g_editingField = qtrue;
                    dc.sh().g_editItem = Some(item);
                    dc.setOverstrikeMode(qtrue);
                } else {
                    Item_Action(dc, item);
                }
            }
        }
        _ => {}
    }
}

pub fn ToWindowCoords(x: &mut f32, y: &mut f32, window: &Window) {
    if window.border != 0 {
        *x += window.borderSize;
        *y += window.borderSize;
    }
    *x += window.rect.x;
    *y += window.rect.y;
}

pub fn Item_SetTextExtents(dc: &mut dyn UiHost, item: ItemRef, width: &mut c_int, height: &mut c_int, text: &CStr) {
    let textPtr: &CStr = text;

    {
        let it = dc.sh().item(item);
        *width = pb_ftoi(it.textRect.w);
        *height = pb_ftoi(it.textRect.h);
    }

    // keeps us from computing the widths and heights more than once
    let (type_, textalignment) = {
        let it = dc.sh().item(item);
        (it.type_, it.textalignment)
    };
    if *width == 0 || (type_ == ITEM_TYPE_OWNERDRAW && textalignment == ITEM_ALIGN_CENTER) {
        let (itemText, textscale, ownerDraw, cvar) = {
            let it = dc.sh().item(item);
            (it.text, it.textscale, it.window.ownerDraw, it.cvar)
        };
        let itemText = pb_cs0(dc, itemText);
        let mut originalWidth: c_int = dc.textWidth(&itemText, textscale, 0);

        if type_ == ITEM_TYPE_OWNERDRAW && (textalignment == ITEM_ALIGN_CENTER || textalignment == ITEM_ALIGN_RIGHT) {
            originalWidth = originalWidth.wrapping_add(dc.ownerDrawWidth(ownerDraw, textscale));
        } else if type_ == ITEM_TYPE_EDITFIELD && textalignment == ITEM_ALIGN_CENTER && cvar.is_some() {
            let mut buff: [c_char; 256] = [0; 256];
            let cvar = pb_cs0(dc, cvar);
            dc.getCVarString(&cvar, &mut buff);
            originalWidth = originalWidth.wrapping_add(dc.textWidth(&q3core::cstr_raw::cstr(&buff), textscale, 0));
        }

        *width = dc.textWidth(textPtr, textscale, 0);
        *height = dc.textHeight(textPtr, textscale, 0);
        let it = dc.sh().item_mut(item);
        it.textRect.w = *width as f32;
        it.textRect.h = *height as f32;
        it.textRect.x = it.textalignx;
        it.textRect.y = it.textaligny;
        if it.textalignment == ITEM_ALIGN_RIGHT {
            it.textRect.x = it.textalignx - originalWidth as f32;
        } else if it.textalignment == ITEM_ALIGN_CENTER {
            it.textRect.x = it.textalignx - (originalWidth / 2) as f32;
        }

        ToWindowCoords(&mut it.textRect.x, &mut it.textRect.y, &it.window);
    }
}

pub fn Item_TextColor(dc: &mut dyn UiHost, item: ItemRef, newColor: &mut vec4_t) {
    let mut lowLight: vec4_t = [0.0; 4];
    let parent = item.menu();
    let (fadeClamp, fadeCycle, fadeAmount, focusColor, disableColor) = {
        let m = dc.sh().menu(parent);
        (m.fadeClamp, m.fadeCycle, m.fadeAmount, m.focusColor, m.disableColor)
    };
    let realTime = pb_rt(dc);

    {
        let w = &mut dc.sh().item_mut(item).window;
        Fade(realTime, &mut w.flags, &mut w.foreColor[3], fadeClamp, &mut w.nextTime, fadeCycle, qtrue, fadeAmount);
    }

    let (flags, foreColor, textStyle) = {
        let it = dc.sh().item(item);
        (it.window.flags, it.window.foreColor, it.textStyle)
    };
    if flags & WINDOW_HASFOCUS != 0 {
        lowLight[0] = 0.8 * focusColor[0];
        lowLight[1] = 0.8 * focusColor[1];
        lowLight[2] = 0.8 * focusColor[2];
        lowLight[3] = 0.8 * focusColor[3];
        LerpColor(&focusColor, &lowLight, newColor, 0.5 + 0.5 * sin((realTime / PULSE_DIVISOR) as f32));
    } else if textStyle == ITEM_TEXTSTYLE_BLINK && (realTime / BLINK_DIVISOR) & 1 == 0 {
        lowLight[0] = 0.8 * foreColor[0];
        lowLight[1] = 0.8 * foreColor[1];
        lowLight[2] = 0.8 * foreColor[2];
        lowLight[3] = 0.8 * foreColor[3];
        LerpColor(&foreColor, &lowLight, newColor, 0.5 + 0.5 * sin((realTime / PULSE_DIVISOR) as f32));
    } else {
        *newColor = foreColor;
        // items can be enabled and disabled based on cvars
    }

    let (enableCvar, cvarTest, cvarFlags) = {
        let it = dc.sh().item(item);
        (it.enableCvar, it.cvarTest, it.cvarFlags)
    };
    let enableCvar = pb_cs0(dc, enableCvar);
    let cvarTest = pb_cs0(dc, cvarTest);
    if !enableCvar.is_empty() && !cvarTest.is_empty() {
        if cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(dc, item, CVAR_ENABLE) == 0 {
            *newColor = disableColor;
        }
    }
}

pub fn Item_Text_AutoWrapped_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut text: [c_char; 1024] = [0; 1024];
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut width: c_int = 0;
    let mut height: c_int = 0;
    let mut len: c_int;
    let mut textWidth: c_int;
    let mut newLine: c_int;
    let mut newLineWidth: c_int;
    let mut y: f32;
    let mut color: vec4_t = [0.0; 4];

    textWidth = 0;
    let mut newLinePtr: usize = 0;

    let (itemText, cvar) = {
        let it = dc.sh().item(item);
        (it.text, it.cvar)
    };
    let textOwned: CString;
    if itemText.is_none() {
        if cvar.is_none() {
            return;
        } else {
            let cvar = pb_cs0(dc, cvar);
            dc.getCVarString(&cvar, &mut text);
            textOwned = q3core::cstr_raw::cstr(&text).to_owned();
        }
    } else {
        textOwned = pb_cs0(dc, itemText);
    }
    let textPtr: &CStr = &textOwned;
    if textPtr.to_bytes().is_empty() {
        return;
    }
    Item_TextColor(dc, item, &mut color);
    Item_SetTextExtents(dc, item, &mut width, &mut height, textPtr);

    let (textscale, textStyle, textalignx, textaligny, textalignment, rectw) = {
        let it = dc.sh().item(item);
        (it.textscale, it.textStyle, it.textalignx, it.textaligny, it.textalignment, it.window.rect.w)
    };
    y = textaligny;
    len = 0;
    buff[0] = 0;
    newLine = 0;
    newLineWidth = 0;
    // the characters with the NUL, p an index in them
    let tb = textPtr.to_bytes_with_nul();
    let mut p: usize = 0;
    loop {
        let c = tb[p];
        if c == b' ' || c == b'\t' || c == b'\n' || c == 0 {
            newLine = len;
            newLinePtr = p + 1;
            newLineWidth = textWidth;
        }
        textWidth = dc.textWidth(&q3core::cstr_raw::cstr(&buff), textscale, 0);
        if (newLine != 0 && textWidth as f32 > rectw) || c == b'\n' || c == 0 {
            if len != 0 {
                {
                    let it = dc.sh().item_mut(item);
                    if textalignment == ITEM_ALIGN_LEFT {
                        it.textRect.x = textalignx;
                    } else if textalignment == ITEM_ALIGN_RIGHT {
                        it.textRect.x = textalignx - newLineWidth as f32;
                    } else if textalignment == ITEM_ALIGN_CENTER {
                        it.textRect.x = textalignx - (newLineWidth / 2) as f32;
                    }
                    it.textRect.y = y;
                    ToWindowCoords(&mut it.textRect.x, &mut it.textRect.y, &it.window);
                }
                //
                buff[newLine as usize] = 0;
                let (tx, ty) = {
                    let it = dc.sh().item(item);
                    (it.textRect.x, it.textRect.y)
                };
                dc.drawText(tx, ty, textscale, &color, &q3core::cstr_raw::cstr(&buff), 0.0, 0, textStyle);
            }
            if c == 0 {
                break;
            }
            //
            y += height.wrapping_add(5) as f32;
            p = newLinePtr;
            len = 0;
            newLine = 0;
            newLineWidth = 0;
            continue;
        }
        // Found in the C: a run of over 1023 characters with no break
        // writes past buff; the copy stops at the bound here.
        if len as usize >= buff.len() - 1 {
            break;
        }
        buff[len as usize] = c as c_char;
        len += 1;
        p += 1;
        buff[len as usize] = 0;
    }
}
