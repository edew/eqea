//! huffman.c: the adaptive Huffman coder (Sayood, "Introduction to Data
//! Compression") that compresses every network message byte by byte.
//!
//! The tree lives in a fixed node array linked by `u16` indices. Ranks are
//! implied by the nodes' places in a doubly-linked list, and nodes of equal
//! weight share a block "head" slot, taken from a free list. The algorithm is
//! the C's step for step, slot reuse included, so both ends of a connection
//! agree with the original.

use std::ffi::c_int;

use crate::msg::msg_buffer;
use crate::sys::msg_t;

pub const HMAX: usize = 256;
/// Not Yet Transmitted: the escape before a symbol's first appearance.
pub const NYT: c_int = HMAX as c_int;
pub const INTERNAL_NODE: c_int = HMAX as c_int + 1;

const NODES: usize = 768;
/// The null link.
const NONE: u16 = u16::MAX;

#[derive(Clone, Copy)]
struct Node {
    left: u16,
    right: u16,
    parent: u16,
    next: u16,
    prev: u16,
    /// the slot in `ptrs` holding the highest ranked node of this node's
    /// block (nodes of equal weight)
    head: u16,
    weight: c_int,
    symbol: c_int,
}

const EMPTY: Node =
    Node { left: NONE, right: NONE, parent: NONE, next: NONE, prev: NONE, head: NONE, weight: 0, symbol: 0 };

/// huff_t: one adaptive tree.
#[derive(Clone)]
pub struct Huff {
    bloc_node: u16,
    bloc_ptrs: u16,
    tree: u16,
    lhead: u16,
    loc: [u16; HMAX + 1],
    /// first free slot of `ptrs`; a free slot holds the next free one
    freelist: u16,
    nodes: [Node; NODES],
    ptrs: [u16; NODES],
}

/// huffman_t: msg.c's pair of trees.
pub struct Huffman {
    pub compressor: Huff,
    pub decompressor: Huff,
}

/// Write `bit` at bit `*at` of `out`, LSB first; a write past the buffer is
/// dropped.
pub fn put_bit(bit: c_int, out: &mut [u8], at: &mut c_int) {
    if let Some(byte) = out.get_mut((*at >> 3) as usize) {
        if *at & 7 == 0 {
            *byte = 0;
        }
        *byte |= (bit << (*at & 7)) as u8;
    }
    *at += 1;
}

/// Read bit `*at` of `input`, LSB first; past the buffer reads 0.
pub fn get_bit(input: &[u8], at: &mut c_int) -> c_int {
    let t = input.get((*at >> 3) as usize).map_or(0, |&b| (b >> (*at & 7)) as c_int & 1);
    *at += 1;
    t
}

impl Huff {
    /// A tree holding only the NYT node.
    pub fn new() -> Box<Huff> {
        let mut h = Box::new(Huff {
            bloc_node: 1,
            bloc_ptrs: 0,
            tree: 0,
            lhead: 0,
            loc: [NONE; HMAX + 1],
            freelist: NONE,
            nodes: [EMPTY; NODES],
            ptrs: [NONE; NODES],
        });
        h.loc[NYT as usize] = 0;
        h.nodes[0].symbol = NYT;
        h
    }

    fn get_ppnode(&mut self) -> u16 {
        if self.freelist == NONE {
            let p = self.bloc_ptrs;
            self.bloc_ptrs += 1;
            p
        } else {
            let p = self.freelist;
            self.freelist = self.ptrs[p as usize];
            p
        }
    }

    fn free_ppnode(&mut self, ppnode: u16) {
        self.ptrs[ppnode as usize] = self.freelist;
        self.freelist = ppnode;
    }

    fn n(&mut self, i: u16) -> &mut Node {
        &mut self.nodes[i as usize]
    }

    /// The node at the head of `i`'s block.
    fn head_node(&self, i: u16) -> u16 {
        self.ptrs[self.nodes[i as usize].head as usize]
    }

    fn set_head_node(&mut self, i: u16, v: u16) {
        let slot = self.nodes[i as usize].head;
        self.ptrs[slot as usize] = v;
    }

    /// Swap two nodes' places in the tree.
    fn swap(&mut self, node1: u16, node2: u16) {
        let par1 = self.n(node1).parent;
        let par2 = self.n(node2).parent;
        if par1 != NONE {
            if self.n(par1).left == node1 {
                self.n(par1).left = node2;
            } else {
                self.n(par1).right = node2;
            }
        } else {
            self.tree = node2;
        }
        if par2 != NONE {
            if self.n(par2).left == node2 {
                self.n(par2).left = node1;
            } else {
                self.n(par2).right = node1;
            }
        } else {
            self.tree = node1;
        }
        self.n(node1).parent = par2;
        self.n(node2).parent = par1;
    }

    /// Swap two nodes' places in the list (their ranks).
    fn swaplist(&mut self, node1: u16, node2: u16) {
        let par1 = self.n(node1).next;
        self.n(node1).next = self.n(node2).next;
        self.n(node2).next = par1;

        let par1 = self.n(node1).prev;
        self.n(node1).prev = self.n(node2).prev;
        self.n(node2).prev = par1;

        if self.n(node1).next == node1 {
            self.n(node1).next = node2;
        }
        if self.n(node2).next == node2 {
            self.n(node2).next = node1;
        }
        for a in [node1, node2] {
            let next = self.n(a).next;
            if next != NONE {
                self.n(next).prev = a;
            }
        }
        for a in [node1, node2] {
            let prev = self.n(a).prev;
            if prev != NONE {
                self.n(prev).next = a;
            }
        }
    }

    fn increment(&mut self, mut node: u16) {
        // the C recurses into the parent before the last step; keep the
        // nodes whose last step is pending
        let mut pending = [NONE; NODES];
        let mut depth = 0;
        while node != NONE {
            let next = self.n(node).next;
            if next != NONE && self.n(next).weight == self.n(node).weight {
                let lnode = self.head_node(node);
                if lnode != self.n(node).parent {
                    self.swap(lnode, node);
                }
                self.swaplist(lnode, node);
            }
            let prev = self.n(node).prev;
            if prev != NONE && self.n(prev).weight == self.n(node).weight {
                self.set_head_node(node, prev);
            } else {
                self.set_head_node(node, NONE);
                let slot = self.n(node).head;
                self.free_ppnode(slot);
            }
            self.n(node).weight += 1;
            let next = self.n(node).next;
            if next != NONE && self.n(next).weight == self.n(node).weight {
                self.n(node).head = self.n(next).head;
            } else {
                let slot = self.get_ppnode();
                self.n(node).head = slot;
                self.ptrs[slot as usize] = node;
            }
            let parent = self.n(node).parent;
            if parent == NONE {
                break;
            }
            pending[depth] = node;
            depth += 1;
            node = parent;
        }
        while depth > 0 {
            depth -= 1;
            let node = pending[depth];
            let parent = self.n(node).parent;
            if self.n(node).prev == parent {
                self.swaplist(node, parent);
                if self.head_node(node) == node {
                    self.set_head_node(node, parent);
                }
            }
        }
    }

    /// Count one more occurrence of `ch`, adding it to the tree the first
    /// time (Huff_addRef).
    pub fn add_ref(&mut self, ch: u8) {
        if self.loc[ch as usize] != NONE {
            self.increment(self.loc[ch as usize]);
            return;
        }
        // the symbol's first appearance: split the NYT node
        let tnode = self.bloc_node;
        let tnode2 = self.bloc_node + 1;
        self.bloc_node += 2;
        let lhead = self.lhead;

        for (node, symbol) in [(tnode2, INTERNAL_NODE), (tnode, ch as c_int)] {
            self.n(node).symbol = symbol;
            self.n(node).weight = 1;
            let first = self.n(lhead).next;
            self.n(node).next = first;
            if first != NONE {
                self.n(first).prev = node;
                if self.n(first).weight == 1 {
                    self.n(node).head = self.n(first).head;
                } else {
                    // never happens for tnode, which then heads with tnode2
                    let slot = self.get_ppnode();
                    self.n(node).head = slot;
                    self.ptrs[slot as usize] = tnode2;
                }
            } else {
                // never happens for tnode
                let slot = self.get_ppnode();
                self.n(node).head = slot;
                self.ptrs[slot as usize] = node;
            }
            self.n(lhead).next = node;
            self.n(node).prev = lhead;
        }
        self.n(tnode).left = NONE;
        self.n(tnode).right = NONE;

        let lparent = self.n(lhead).parent;
        if lparent != NONE {
            // lhead is the NYT node
            if self.n(lparent).left == lhead {
                self.n(lparent).left = tnode2;
            } else {
                self.n(lparent).right = tnode2;
            }
        } else {
            self.tree = tnode2;
        }
        self.n(tnode2).right = tnode;
        self.n(tnode2).left = lhead;
        self.n(tnode2).parent = lparent;
        self.n(lhead).parent = tnode2;
        self.n(tnode).parent = tnode2;

        self.loc[ch as usize] = tnode;
        let parent = self.n(tnode2).parent;
        self.increment(parent);
    }

    /// Walk from the root to a leaf, reading a bit per branch; None for a
    /// broken tree.
    fn receive_symbol(&self, input: &[u8], at: &mut c_int) -> Option<c_int> {
        let mut node = self.tree;
        while node != NONE && self.nodes[node as usize].symbol == INTERNAL_NODE {
            let n = &self.nodes[node as usize];
            node = if get_bit(input, at) != 0 { n.right } else { n.left };
        }
        (node != NONE).then(|| self.nodes[node as usize].symbol)
    }

    /// Read one symbol at bit `*at` (Huff_offsetReceive); 0, without moving,
    /// for a broken tree.
    pub fn receive(&self, input: &[u8], at: &mut c_int) -> c_int {
        let mut bits = *at;
        match self.receive_symbol(input, &mut bits) {
            Some(s) => {
                *at = bits;
                s
            }
            None => 0,
        }
    }

    /// Write the prefix code of `node`: the path from the root.
    fn send(&self, node: u16, out: &mut [u8], at: &mut c_int) {
        let mut path = [0u8; NODES];
        let mut len = 0;
        let mut child = node;
        let mut parent = self.nodes[node as usize].parent;
        while parent != NONE {
            path[len] = (self.nodes[parent as usize].right == child) as u8;
            len += 1;
            child = parent;
            parent = self.nodes[parent as usize].parent;
        }
        for &b in path[..len].iter().rev() {
            put_bit(b as c_int, out, at);
        }
    }

    /// Write the code of a symbol already in the tree at bit `*at`
    /// (Huff_offsetTransmit).
    pub fn transmit(&self, ch: u8, out: &mut [u8], at: &mut c_int) {
        self.send(self.loc[ch as usize], out, at);
    }

    /// Write `ch`, or the NYT code and its 8 bits if it is new.
    fn transmit_adaptive(&self, ch: u8, out: &mut [u8], at: &mut c_int) {
        let loc = self.loc[ch as usize];
        if loc == NONE {
            self.send(self.loc[NYT as usize], out, at);
            for i in (0..8).rev() {
                put_bit((ch as c_int >> i) & 1, out, at);
            }
        } else {
            self.send(loc, out, at);
        }
    }
}

/// Decompress a whole message from byte `offset` on, in place.
pub fn Huff_Decompress(m: &mut msg_t, offset: c_int) {
    let size = m.cursize - offset;
    if size <= 0 || offset < 0 {
        return;
    }
    // SAFETY: the msg_t came from MSG_Init
    let buffer = unsafe { msg_buffer(m) }.get_mut(offset as usize..).unwrap_or_default();
    let mut huff = Huff::new();

    let byte = |i: usize| buffer.get(i).copied().unwrap_or(0) as c_int;
    let mut cch = byte(0) * 256 + byte(1);
    // don't overflow with bad messages
    if cch > m.maxsize - offset {
        cch = m.maxsize - offset;
    }
    let mut seq = vec![0u8; cch.max(0) as usize];
    let mut at = 16;
    for slot in seq.iter_mut() {
        // don't read past the message
        if (at >> 3) > size {
            *slot = 0;
            break;
        }
        let mut ch = huff.receive_symbol(buffer, &mut at).unwrap_or(0);
        if ch == NYT {
            ch = 0;
            for _ in 0..8 {
                ch = (ch << 1) + get_bit(buffer, &mut at);
            }
        }
        *slot = ch as u8;
        huff.add_ref(ch as u8);
    }
    m.cursize = cch + offset;
    buffer[..seq.len()].copy_from_slice(&seq);
}

/// Compress a whole message from byte `offset` on, in place.
pub fn Huff_Compress(m: &mut msg_t, offset: c_int) {
    let size = m.cursize - offset;
    if size <= 0 || offset < 0 {
        return;
    }
    // SAFETY: the msg_t came from MSG_Init
    let buffer = unsafe { msg_buffer(m) }.get_mut(offset as usize..).unwrap_or_default();
    let size = (size as usize).min(buffer.len());
    let mut huff = Huff::new();

    let mut seq = vec![0u8; 65536];
    seq[0] = (size >> 8) as u8;
    seq[1] = (size & 0xff) as u8;
    let mut at = 16;
    for &ch in &buffer[..size] {
        huff.transmit_adaptive(ch, &mut seq, &mut at);
        huff.add_ref(ch);
    }
    at += 8; // the next byte
    let n = (at >> 3) as usize;
    m.cursize = n as c_int + offset;
    let n = n.min(buffer.len());
    buffer[..n].copy_from_slice(&seq[..n]);
}
