//! huffman.c: the adaptive Huffman coder (Sayood, "Introduction to Data
//! Compression") that compresses every network message byte by byte.
//!
//! msg.c, still C, keeps a `huffman_t` of its own and reads its fields, so
//! the tree keeps the C layout: nodes in a fixed array linked by pointers,
//! ranks implied by their place in a doubly-linked list, and blocks of equal
//! weight sharing a head pointer from a free list. The algorithm is the C's
//! step for step, so both ends of a connection agree with the original.
//! Once msg.c is Rust too, this can become an index-based tree.

use std::ffi::c_int;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI32, Ordering};

use crate::sys::msg_t as Msg;

pub const HMAX: c_int = 256;
/// Not Yet Transmitted: the escape before a symbol's first appearance.
pub const NYT: c_int = HMAX;
pub const INTERNAL_NODE: c_int = HMAX + 1;

#[repr(C)]
pub struct Node {
    pub left: *mut Node,
    pub right: *mut Node,
    pub parent: *mut Node,
    pub next: *mut Node,
    pub prev: *mut Node,
    /// highest ranked node in this node's block (equal weights)
    pub head: *mut *mut Node,
    pub weight: c_int,
    pub symbol: c_int,
}

/// huff_t
#[repr(C)]
pub struct Huff {
    pub bloc_node: c_int,
    pub bloc_ptrs: c_int,
    pub tree: *mut Node,
    pub lhead: *mut Node,
    pub ltail: *mut Node,
    pub loc: [*mut Node; HMAX as usize + 1],
    pub freelist: *mut *mut Node,
    pub node_list: [Node; 768],
    pub node_ptrs: [*mut Node; 768],
}

/// huffman_t
#[repr(C)]
pub struct Huffman {
    pub compressor: Huff,
    pub decompressor: Huff,
}

/// The C's global bit position, which Huff_Receive and Huff_transmit carry
/// from one call to the next.
static BLOC: AtomicI32 = AtomicI32::new(0);

/// A bit cursor into a byte buffer, LSB first as the C writes them.
struct Bits {
    at: c_int,
}

impl Bits {
    unsafe fn put(&mut self, bit: c_int, out: *mut u8) {
        let byte = out.add((self.at >> 3) as usize);
        if self.at & 7 == 0 {
            *byte = 0;
        }
        *byte |= (bit << (self.at & 7)) as u8;
        self.at += 1;
    }

    unsafe fn get(&mut self, input: *const u8) -> c_int {
        let t = (*input.add((self.at >> 3) as usize) >> (self.at & 7)) as c_int & 1;
        self.at += 1;
        t
    }
}

unsafe fn get_ppnode(huff: *mut Huff) -> *mut *mut Node {
    if (*huff).freelist.is_null() {
        let p = (*huff).node_ptrs.as_mut_ptr().add((*huff).bloc_ptrs as usize);
        (*huff).bloc_ptrs += 1;
        p
    } else {
        let p = (*huff).freelist;
        (*huff).freelist = *p as *mut *mut Node;
        p
    }
}

unsafe fn free_ppnode(huff: *mut Huff, ppnode: *mut *mut Node) {
    *ppnode = (*huff).freelist as *mut Node;
    (*huff).freelist = ppnode;
}

/// Swap two nodes' places in the tree.
unsafe fn swap(huff: *mut Huff, node1: *mut Node, node2: *mut Node) {
    let par1 = (*node1).parent;
    let par2 = (*node2).parent;
    if !par1.is_null() {
        if (*par1).left == node1 {
            (*par1).left = node2;
        } else {
            (*par1).right = node2;
        }
    } else {
        (*huff).tree = node2;
    }
    if !par2.is_null() {
        if (*par2).left == node2 {
            (*par2).left = node1;
        } else {
            (*par2).right = node1;
        }
    } else {
        (*huff).tree = node1;
    }
    (*node1).parent = par2;
    (*node2).parent = par1;
}

/// Swap two nodes' places in the list (their ranks).
unsafe fn swaplist(node1: *mut Node, node2: *mut Node) {
    let par1 = (*node1).next;
    (*node1).next = (*node2).next;
    (*node2).next = par1;

    let par1 = (*node1).prev;
    (*node1).prev = (*node2).prev;
    (*node2).prev = par1;

    if (*node1).next == node1 {
        (*node1).next = node2;
    }
    if (*node2).next == node2 {
        (*node2).next = node1;
    }
    if !(*node1).next.is_null() {
        (*(*node1).next).prev = node1;
    }
    if !(*node2).next.is_null() {
        (*(*node2).next).prev = node2;
    }
    if !(*node1).prev.is_null() {
        (*(*node1).prev).next = node1;
    }
    if !(*node2).prev.is_null() {
        (*(*node2).prev).next = node2;
    }
}

unsafe fn increment(huff: *mut Huff, node: *mut Node) {
    if node.is_null() {
        return;
    }
    let next = (*node).next;
    if !next.is_null() && (*next).weight == (*node).weight {
        let lnode = *(*node).head;
        if lnode != (*node).parent {
            swap(huff, lnode, node);
        }
        swaplist(lnode, node);
    }
    let prev = (*node).prev;
    if !prev.is_null() && (*prev).weight == (*node).weight {
        *(*node).head = prev;
    } else {
        *(*node).head = null_mut();
        free_ppnode(huff, (*node).head);
    }
    (*node).weight += 1;
    let next = (*node).next;
    if !next.is_null() && (*next).weight == (*node).weight {
        (*node).head = (*next).head;
    } else {
        (*node).head = get_ppnode(huff);
        *(*node).head = node;
    }
    if !(*node).parent.is_null() {
        increment(huff, (*node).parent);
        if (*node).prev == (*node).parent {
            swaplist(node, (*node).parent);
            if *(*node).head == node {
                *(*node).head = (*node).parent;
            }
        }
    }
}

/// Count one more occurrence of `ch`, adding it to the tree the first time.
///
/// # Safety
/// `huff` must be a tree set up by Huff_Init (or the same steps).
#[no_mangle]
pub unsafe extern "C" fn Huff_addRef(huff: *mut Huff, ch: u8) {
    let h = &mut *huff;
    if h.loc[ch as usize].is_null() {
        // the symbol's first appearance: split the NYT node
        let tnode: *mut Node = &mut h.node_list[h.bloc_node as usize];
        h.bloc_node += 1;
        let tnode2: *mut Node = &mut h.node_list[h.bloc_node as usize];
        h.bloc_node += 1;
        let lhead = h.lhead;

        (*tnode2).symbol = INTERNAL_NODE;
        (*tnode2).weight = 1;
        (*tnode2).next = (*lhead).next;
        if !(*lhead).next.is_null() {
            (*(*lhead).next).prev = tnode2;
            if (*(*lhead).next).weight == 1 {
                (*tnode2).head = (*(*lhead).next).head;
            } else {
                (*tnode2).head = get_ppnode(huff);
                *(*tnode2).head = tnode2;
            }
        } else {
            (*tnode2).head = get_ppnode(huff);
            *(*tnode2).head = tnode2;
        }
        (*lhead).next = tnode2;
        (*tnode2).prev = lhead;

        (*tnode).symbol = ch as c_int;
        (*tnode).weight = 1;
        (*tnode).next = (*lhead).next;
        if !(*lhead).next.is_null() {
            (*(*lhead).next).prev = tnode;
            if (*(*lhead).next).weight == 1 {
                (*tnode).head = (*(*lhead).next).head;
            } else {
                // never happens
                (*tnode).head = get_ppnode(huff);
                *(*tnode).head = tnode2;
            }
        } else {
            // never happens
            (*tnode).head = get_ppnode(huff);
            *(*tnode).head = tnode;
        }
        (*lhead).next = tnode;
        (*tnode).prev = lhead;
        (*tnode).left = null_mut();
        (*tnode).right = null_mut();

        let lparent = (*lhead).parent;
        if !lparent.is_null() {
            // lhead is the NYT node
            if (*lparent).left == lhead {
                (*lparent).left = tnode2;
            } else {
                (*lparent).right = tnode2;
            }
        } else {
            (*huff).tree = tnode2;
        }
        (*tnode2).right = tnode;
        (*tnode2).left = lhead;
        (*tnode2).parent = lparent;
        (*lhead).parent = tnode2;
        (*tnode).parent = tnode2;

        (*huff).loc[ch as usize] = tnode;
        increment(huff, (*tnode2).parent);
    } else {
        increment(huff, h.loc[ch as usize]);
    }
}

/// Walk from `node` down to a leaf, reading a bit per branch.
unsafe fn receive(mut node: *mut Node, input: *const u8, bits: &mut Bits) -> Option<c_int> {
    while !node.is_null() && (*node).symbol == INTERNAL_NODE {
        node = if bits.get(input) != 0 { (*node).right } else { (*node).left };
    }
    if node.is_null() {
        None
    } else {
        Some((*node).symbol)
    }
}

/// Write the prefix code of `node`: the path from the root.
unsafe fn send(node: *mut Node, child: *mut Node, out: *mut u8, bits: &mut Bits) {
    if !(*node).parent.is_null() {
        send((*node).parent, node, out, bits);
    }
    if !child.is_null() {
        bits.put(((*node).right == child) as c_int, out);
    }
}

unsafe fn transmit(huff: *mut Huff, ch: c_int, out: *mut u8, bits: &mut Bits) {
    let loc = (*huff).loc[ch as usize];
    if loc.is_null() {
        // not seen yet: NYT's code, then the symbol's 8 bits
        transmit(huff, NYT, out, bits);
        for i in (0..8).rev() {
            bits.put((ch >> i) & 1, out);
        }
    } else {
        send(loc, null_mut(), out, bits);
    }
}

/// # Safety
/// `fout` must have room for bit `*offset`.
#[no_mangle]
pub unsafe extern "C" fn Huff_putBit(bit: c_int, fout: *mut u8, offset: *mut c_int) {
    let mut bits = Bits { at: *offset };
    bits.put(bit, fout);
    BLOC.store(bits.at, Ordering::Relaxed);
    *offset = bits.at;
}

/// # Safety
/// `fin` must hold bit `*offset`.
#[no_mangle]
pub unsafe extern "C" fn Huff_getBit(fin: *mut u8, offset: *mut c_int) -> c_int {
    let mut bits = Bits { at: *offset };
    let t = bits.get(fin);
    BLOC.store(bits.at, Ordering::Relaxed);
    *offset = bits.at;
    t
}

/// Read one symbol at the global bit position.
///
/// # Safety
/// `node` must be a tree's root and `fin` hold the symbol's code.
#[no_mangle]
pub unsafe extern "C" fn Huff_Receive(node: *mut Node, ch: *mut c_int, fin: *mut u8) -> c_int {
    let mut bits = Bits { at: BLOC.load(Ordering::Relaxed) };
    let r = receive(node, fin, &mut bits);
    BLOC.store(bits.at, Ordering::Relaxed);
    match r {
        Some(s) => {
            *ch = s;
            s
        }
        None => 0,
    }
}

/// Read one symbol at bit `*offset`; `*ch` is 0 for a broken tree.
///
/// # Safety
/// `node` must be a tree's root and `fin` hold the symbol's code.
#[no_mangle]
pub unsafe extern "C" fn Huff_offsetReceive(node: *mut Node, ch: *mut c_int, fin: *mut u8, offset: *mut c_int) {
    let mut bits = Bits { at: *offset };
    let r = receive(node, fin, &mut bits);
    BLOC.store(bits.at, Ordering::Relaxed);
    match r {
        Some(s) => {
            *ch = s;
            *offset = bits.at;
        }
        None => *ch = 0,
    }
}

/// Write one symbol at the global bit position.
///
/// # Safety
/// `huff` must be a tree and `fout` have room for the code.
#[no_mangle]
pub unsafe extern "C" fn Huff_transmit(huff: *mut Huff, ch: c_int, fout: *mut u8) {
    let mut bits = Bits { at: BLOC.load(Ordering::Relaxed) };
    transmit(huff, ch, fout, &mut bits);
    BLOC.store(bits.at, Ordering::Relaxed);
}

/// Write the code of a symbol already in the tree at bit `*offset`.
///
/// # Safety
/// `huff` must be a tree holding `ch` and `fout` have room for the code.
#[no_mangle]
pub unsafe extern "C" fn Huff_offsetTransmit(huff: *mut Huff, ch: c_int, fout: *mut u8, offset: *mut c_int) {
    let mut bits = Bits { at: *offset };
    send((*huff).loc[ch as usize], null_mut(), fout, &mut bits);
    BLOC.store(bits.at, Ordering::Relaxed);
    *offset = bits.at;
}

/// A tree holding only the NYT node.
unsafe fn init_tree(huff: *mut Huff, set_ltail: bool) {
    std::ptr::write_bytes(huff, 0, 1);
    let h = &mut *huff;
    let nyt: *mut Node = &mut h.node_list[0];
    h.bloc_node = 1;
    h.tree = nyt;
    h.lhead = nyt;
    if set_ltail {
        h.ltail = nyt;
    }
    h.loc[NYT as usize] = nyt;
    (*nyt).symbol = NYT;
}

/// # Safety
/// `huff` must point to a huffman_t.
#[no_mangle]
pub unsafe extern "C" fn Huff_Init(huff: *mut Huffman) {
    init_tree(&mut (*huff).decompressor, true);
    init_tree(&mut (*huff).compressor, false);
}

/// Decompress a whole message from byte `offset` on, in place.
///
/// # Safety
/// `mbuf` must describe a valid buffer of `maxsize` bytes.
#[no_mangle]
pub unsafe extern "C" fn Huff_Decompress(mbuf: *mut Msg, offset: c_int) {
    let m = &mut *mbuf;
    let size = m.cursize - offset;
    if size <= 0 {
        return;
    }
    let buffer = m.data.add(offset as usize);
    let mut huff: Box<Huff> = Box::new(std::mem::zeroed());
    init_tree(&mut *huff, true);

    let mut cch = *buffer as c_int * 256 + *buffer.add(1) as c_int;
    // don't overflow with bad messages
    if cch > m.maxsize - offset {
        cch = m.maxsize - offset;
    }
    let mut seq = vec![0u8; cch.max(0) as usize];
    let mut bits = Bits { at: 16 };
    for slot in seq.iter_mut() {
        // don't read past the message
        if (bits.at >> 3) > size {
            *slot = 0;
            break;
        }
        let mut ch = receive(huff.tree, buffer, &mut bits).unwrap_or(0);
        if ch == NYT {
            ch = 0;
            for _ in 0..8 {
                ch = (ch << 1) + bits.get(buffer);
            }
        }
        *slot = ch as u8;
        Huff_addRef(&mut *huff, ch as u8);
    }
    BLOC.store(bits.at, Ordering::Relaxed);
    m.cursize = cch + offset;
    std::ptr::copy_nonoverlapping(seq.as_ptr(), buffer, seq.len());
}

/// Compress a whole message from byte `offset` on, in place.
///
/// # Safety
/// `mbuf` must describe a valid buffer with room for the result.
#[no_mangle]
pub unsafe extern "C" fn Huff_Compress(mbuf: *mut Msg, offset: c_int) {
    let m = &mut *mbuf;
    let size = m.cursize - offset;
    if size <= 0 {
        return;
    }
    let buffer = m.data.add(offset as usize);
    let mut huff: Box<Huff> = Box::new(std::mem::zeroed());
    init_tree(&mut *huff, false);

    let mut seq = vec![0u8; 65536];
    seq[0] = (size >> 8) as u8;
    seq[1] = (size & 0xff) as u8;
    let mut bits = Bits { at: 16 };
    for i in 0..size as usize {
        let ch = *buffer.add(i);
        transmit(&mut *huff, ch as c_int, seq.as_mut_ptr(), &mut bits);
        Huff_addRef(&mut *huff, ch);
    }
    bits.at += 8; // the next byte
    BLOC.store(bits.at, Ordering::Relaxed);
    let n = (bits.at >> 3) as usize;
    m.cursize = n as c_int + offset;
    std::ptr::copy_nonoverlapping(seq.as_ptr(), buffer, n);
}
