//! A state as named fields, for the lockstep differential: [`flatten`]
//! turns any `Debug` value into `path = value` lines (`ent[3].s.pos.trBase[0]
//! = 12.5`), and a [`Delta`] keeps the last frame's lines and says what
//! changed, so a run's output is a small stream that two runs can be
//! compared on, line by line, naming the first field that differs.

use std::collections::BTreeMap;
use std::fmt::Debug;

/// One `Debug` value as (path, value) lines under `prefix`. Reads the
/// derived `{:#?}` layout: structs and arrays nest, scalars are leaves.
pub fn flatten(prefix: &str, v: &dyn Debug, out: &mut Vec<(String, String)>) {
    let text = format!("{v:#?}");
    // each open level: its path and the next index if it is an array
    let mut stack: Vec<(String, usize)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if matches!(line, "}" | "]" | ")" | "}," | "]," | "),") {
            stack.pop();
            continue;
        }
        let here = |stack: &mut Vec<(String, usize)>, name: Option<&str>| -> String {
            let base = stack.last().map_or(prefix.to_owned(), |l| l.0.clone());
            match name {
                Some(f) => format!("{base}.{f}"),
                None => match stack.last_mut() {
                    Some(l) => {
                        l.1 += 1;
                        format!("{base}[{}]", l.1 - 1)
                    }
                    None => base,
                },
            }
        };
        let (name, rest) = match line.split_once(": ") {
            Some((f, r)) if !f.contains(' ') && !f.contains('{') => (Some(f), r),
            _ => (None, line),
        };
        if rest.ends_with('{') || rest.ends_with('[') || rest.ends_with('(') {
            if n == 0 {
                stack.push((prefix.to_owned(), 0));
            } else {
                let p = here(&mut stack, name);
                stack.push((p, 0));
            }
        } else {
            let p = here(&mut stack, name);
            out.push((p, rest.trim_end_matches(',').to_owned()));
        }
    }
}

/// The lines of the last frame, to say what the next one changed.
#[derive(Default)]
pub struct Delta {
    last: BTreeMap<String, String>,
}

impl Delta {
    /// The lines `path = value` for each field of `now` that is new or
    /// changed, and `path = <gone>` for each that vanished, in path order.
    pub fn step(&mut self, now: Vec<(String, String)>) -> Vec<String> {
        let mut cur = BTreeMap::new();
        for (k, v) in now {
            cur.insert(k, v);
        }
        let mut out = Vec::new();
        for (k, v) in &cur {
            if self.last.get(k) != Some(v) {
                out.push(format!("{k} = {v}"));
            }
        }
        for k in self.last.keys() {
            if !cur.contains_key(k) {
                out.push(format!("{k} = <gone>"));
            }
        }
        out.sort();
        self.last = cur;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    struct Inner {
        a: i32,
        v: [f32; 2],
    }
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Outer {
        n: u8,
        i: Inner,
        list: [Inner; 1],
        t: (i32, i32),
        e: [i32; 0],
    }

    #[test]
    fn flattens_names() {
        let o = Outer { n: 1, i: Inner { a: -2, v: [0.5, 1.0] }, list: [Inner { a: 3, v: [0.0, -0.0] }], t: (4, 5), e: [] };
        let mut out = Vec::new();
        flatten("o", &o, &mut out);
        let s: Vec<String> = out.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(
            s,
            [
                "o.n=1", "o.i.a=-2", "o.i.v[0]=0.5", "o.i.v[1]=1.0", "o.list[0].a=3", "o.list[0].v[0]=0.0",
                "o.list[0].v[1]=-0.0", "o.t[0]=4", "o.t[1]=5", "o.e=[]"
            ]
        );
    }

    #[test]
    fn delta_names_changes() {
        let mut d = Delta::default();
        assert_eq!(d.step(vec![("a".into(), "1".into()), ("b".into(), "2".into())]).len(), 2);
        assert_eq!(d.step(vec![("a".into(), "1".into()), ("b".into(), "3".into())]), ["b = 3"]);
        assert_eq!(d.step(vec![("b".into(), "3".into())]), ["a = <gone>"]);
    }
}
