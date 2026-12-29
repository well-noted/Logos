//! Level 4 of the conformance suite (the multiplex design note, section 6): the three Alaska
//! networks of Baggio, BurnSilver, Arenas, Magdanz, Kofinas and De Domenico (2016), PNAS
//! 113(48): 13708-13713, against what the article and its supporting information report.
//!
//! **The data are not here.** The networks are published under the GPL v3 at
//! `github.com/manlius/Alaska`; this repository holds none of them. A test or the report
//! example reads the three files from the folder the environment variable
//! [`ENVIRONMENT`] names, checks each against the SHA-256 recorded here for the commit
//! [`COMMIT`], and skips, saying so, when the variable is not set. `corpus/multiplex/alaska/`
//! has what the replication itself worked out or read from the publications: the layer keys,
//! the curves of the article's Fig. 3 and the bars of the supporting information's Figs. 15
//! to 17.

use std::path::{Path, PathBuf};

use crate::edgelist::{EdgeList, LayerKey};
use crate::network::{Direction, Multiplex};

/// The commit of `github.com/manlius/Alaska` the hashes are of.
pub const COMMIT: &str = "6f3803f855c8d7565076e224c33c69a6fd812067";

/// The environment variable that names the folder holding the three `.edges` files.
pub const ENVIRONMENT: &str = "LOGOS_ALASKA_DATA";

/// One community's network: its file, and what the publications say of it.
#[derive(Debug)]
pub struct Community {
    pub name: &'static str,
    /// The file's name in the data repository (Kaktovik's is spelled without its last letter).
    pub file: &'static str,
    pub sha256: &'static str,
    /// Nodes and layers, as the data repository's README gives them.
    pub nodes: usize,
    pub layers: usize,
    /// Households surveyed (the article's Table 1).
    pub surveyed: usize,
    /// How many of the most productive households the supporting information's bar chart
    /// (Fig. 15, 16 or 17) has removed: the count at which every bar is reproduced.
    pub removed: usize,
    /// The mean decline of flow per layer that chart's caption gives, in percent.
    pub mean_decline: f64,
    key: &'static str,
}

/// The three communities, in the order of the article's figures.
pub const COMMUNITIES: [Community; 3] = [
    Community {
        name: "Wainwright",
        file: "Wainwright.edges",
        sha256: "a09d82fe09dc8f4752b537782709a420c7b7734c3220a3526d884271bc91c252",
        nodes: 218,
        layers: 36,
        surveyed: 146,
        removed: 30,
        mean_decline: 63.0,
        key: include_str!("../../../corpus/multiplex/alaska/Wainwright.layers"),
    },
    Community {
        name: "Kaktovik",
        file: "Kaktovi.edges",
        sha256: "46d3d39688ed02fe0238ee3cb8f8854a33593ebeb83dd7a58fb8da11475e840c",
        nodes: 164,
        layers: 37,
        surveyed: 70,
        removed: 14,
        mean_decline: 73.0,
        key: include_str!("../../../corpus/multiplex/alaska/Kaktovik.layers"),
    },
    Community {
        name: "Venetie",
        file: "Venetie.edges",
        sha256: "55b8469203331d659638c223945e2986035ab217444d5768cf94e232deeab7c1",
        nodes: 206,
        layers: 43,
        surveyed: 84,
        removed: 16,
        mean_decline: 66.0,
        key: include_str!("../../../corpus/multiplex/alaska/Venetie.layers"),
    },
];

/// The folder with the three edge files: the one the environment names, when it does, and
/// otherwise the folder the Alaska example ships them in
/// (`examples/alaska-mixed-economies/data/alaska/`, with the authors' LICENSE), when it is there.
pub fn folder() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os(ENVIRONMENT) {
        return Some(PathBuf::from(named));
    }
    // The source tree this was built from; none in a release package, which carries no path of
    // the computer that built it (`cargo xtask release-build`).
    const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
        None => Some(env!("CARGO_MANIFEST_DIR")),
        Some(_) => None,
    };
    let shipped = Path::new(CHECKOUT?).join("../../examples/alaska-mixed-economies/data/alaska");
    shipped.is_dir().then_some(shipped)
}

/// A community's file, read: the edge list as it is, and the multiplex of its rows within
/// layers over the nodes 1 to N, by the recovered layer key.
pub struct Network {
    pub community: &'static Community,
    pub list: EdgeList,
    pub net: Multiplex,
}

impl Community {
    /// The recovered layer key (`corpus/multiplex/alaska/<name>.layers`).
    pub fn key(&self) -> LayerKey {
        LayerKey::parse(self.key).expect("the layer keys of corpus/multiplex/alaska read")
    }

    /// Reads the community's file from the folder, checking it against the recorded hash.
    pub fn load(&'static self, folder: &Path) -> Result<Network, String> {
        let path = folder.join(self.file);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let hash = sha256(&bytes);
        if hash != self.sha256 {
            return Err(format!(
                "{} is not the file of commit {COMMIT}: its SHA-256 is {hash}, not {}",
                path.display(),
                self.sha256
            ));
        }
        let text = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let list = EdgeList::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let net = list
            .multiplex_over((1..=self.nodes as i64).collect(), &self.key())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Network {
            community: self,
            list,
            net,
        })
    }
}

impl Network {
    /// Each node's out-strength over every row of the file, the rows between layers included
    /// (each with the file's own interlayer weight), summed in file order. For a node active
    /// in k layers that is its giving, plus the interlayer weight times k (k − 1).
    pub fn file_out_strength(&self) -> Vec<f64> {
        let mut sums = vec![0.0; self.net.nodes()];
        for row in &self.list.rows {
            let node = self
                .net
                .node(row.from)
                .expect("the file's nodes are 1 to N");
            sums[node] += row.weight;
        }
        sums
    }

    /// The nodes from the most productive down: by [`Network::file_out_strength`], ties by
    /// smallest number. This is the order that reproduces the supporting information's Figs.
    /// 15 to 17.
    pub fn most_productive(&self) -> Vec<usize> {
        let score = self.file_out_strength();
        let mut order: Vec<usize> = (0..self.net.nodes()).collect();
        order.sort_by(|&a, &b| {
            score[b]
                .partial_cmp(&score[a])
                .expect("weights are numbers")
        });
        order
    }

    /// The nodes that receive food: an incoming link in a layer whose unit is pounds. Only
    /// surveyed households reported what they received, so these are the surveyed households
    /// (to within a few: 144, 77 and 83 against the 146, 70 and 84 surveyed).
    pub fn food_receivers(&self) -> Vec<usize> {
        let mut receives = vec![false; self.net.nodes()];
        for (l, layer) in self.net.layers().iter().enumerate() {
            if layer.attribute("unit") == Some("pounds") {
                for (node, degree) in self.net.degrees(l, Direction::In).iter().enumerate() {
                    if *degree > 0 {
                        receives[node] = true;
                    }
                }
            }
        }
        (0..self.net.nodes()).filter(|&i| receives[i]).collect()
    }

    /// The place of the layer with this label of the supporting information's bar chart.
    pub fn layer_labeled(&self, label: &str) -> Option<usize> {
        self.net
            .layers()
            .iter()
            .position(|l| l.attribute("label") == Some(label))
    }
}

/// One curve of the article's Fig. 3, as the figure's own drawing has it: each vertex as
/// (fraction removed, relative interconnectedness).
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub community: String,
    /// `households`, `relations`, `resources`, `terrestrial`, `marine` or `riverine`.
    pub unit: String,
    pub targeted: bool,
    pub points: Vec<(f64, f64)>,
}

/// The curves of Fig. 3 (`corpus/multiplex/alaska/fig3.txt`).
pub fn fig3() -> Vec<Curve> {
    let mut curves: Vec<Curve> = Vec::new();
    for line in include_str!("../../../corpus/multiplex/alaska/fig3.txt").lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] => {}
            [first, ..] if first.starts_with('#') => {}
            ["curve", community, unit, targeting] => curves.push(Curve {
                community: community.to_string(),
                unit: unit.to_string(),
                targeted: *targeting == "targeted",
                points: Vec::new(),
            }),
            [x, y] => curves
                .last_mut()
                .expect("a point follows a curve line")
                .points
                .push((x.parse().expect("a number"), y.parse().expect("a number"))),
            _ => panic!("fig3.txt: {line}"),
        }
    }
    curves
}

/// One curve of Fig. 3.
pub fn fig3_curve(community: &str, unit: &str, targeted: bool) -> Curve {
    fig3()
        .into_iter()
        .find(|c| c.community == community && c.unit == unit && c.targeted == targeted)
        .unwrap_or_else(|| panic!("Fig. 3 has no {community} {unit} curve"))
}

/// The bars of the supporting information's Figs. 15 to 17
/// (`corpus/multiplex/alaska/si-figs-15-17.txt`) for one community: each layer's label and the
/// percent of its weighted flow lost, as read from the chart.
pub fn bars(community: &str) -> Vec<(String, f64)> {
    include_str!("../../../corpus/multiplex/alaska/si-figs-15-17.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                [name, label, percent] if *name == community => {
                    Some((label.to_string(), percent.parse().expect("a number")))
                }
                _ => None,
            }
        })
        .collect()
}

/// The percent of each layer's weight that is on links with an end among the nodes given: the
/// measure of the supporting information's Figs. 15 to 17. A layer without weight gives 0.
pub fn flow_decline(net: &Multiplex, removed: &[usize]) -> Vec<f64> {
    let mut gone = vec![false; net.nodes()];
    for &node in removed {
        gone[node] = true;
    }
    net.layers()
        .iter()
        .map(|layer| {
            let (mut lost, mut total) = (0.0, 0.0);
            for edge in &layer.edges {
                total += edge.weight;
                if gone[edge.from] || gone[edge.to] {
                    lost += edge.weight;
                }
            }
            if total == 0.0 {
                0.0
            } else {
                100.0 * lost / total
            }
        })
        .collect()
}

/// The mean, sample standard deviation, minimum, maximum and median of the supporting
/// information's Table 1, which counts each node once for every layer it is in: a node in k
/// layers enters the list k times, each time as k. `None` when no node is in a layer.
pub fn layer_count_summary(counts: &[usize]) -> Option<[f64; 5]> {
    let mut list: Vec<f64> = Vec::new();
    for &k in counts {
        for _ in 0..k {
            list.push(k as f64);
        }
    }
    if list.is_empty() {
        return None;
    }
    list.sort_by(|a, b| a.partial_cmp(b).expect("counts"));
    let n = list.len() as f64;
    let mean = list.iter().sum::<f64>() / n;
    let sd = if list.len() < 2 {
        0.0
    } else {
        (list.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0)).sqrt()
    };
    let median = if list.len() % 2 == 1 {
        list[list.len() / 2]
    } else {
        (list[list.len() / 2 - 1] + list[list.len() / 2]) / 2.0
    };
    Some([mean, sd, list[0], list[list.len() - 1], median])
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 (FIPS 180-4), written from the standard, so the data files can be checked without
/// a dependency: the hash of the bytes as 64 lowercase hexadecimal digits.
pub fn sha256(bytes: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    // The message, a 1 bit, zeros to 56 bytes past a multiple of 64, then its length in bits.
    let mut message = bytes.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((bytes.len() as u64) * 8).to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(choose)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(majority);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *state = state.wrapping_add(value);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_gives_the_standards_examples() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn the_keys_curves_and_bars_read() {
        for community in &COMMUNITIES {
            let key = community.key();
            assert_eq!(key.layers.len(), community.layers, "{}", community.name);
            // Layers are numbered 1 to L in the key's order.
            for (place, layer) in key.layers.iter().enumerate() {
                assert_eq!(layer.number, place as i64 + 1);
            }
            let bars = bars(community.name);
            assert_eq!(bars.len(), community.layers, "{}", community.name);
            // Every bar is a layer of the key, by its label.
            for (label, percent) in &bars {
                assert!((0.0..=100.0).contains(percent));
                assert!(
                    key.layers
                        .iter()
                        .any(|l| l.attributes.iter().any(|(a, v)| a == "label" && v == label)),
                    "{}: no layer labeled {label}",
                    community.name
                );
            }
            for unit in [
                "households",
                "relations",
                "resources",
                "terrestrial",
                "marine",
                "riverine",
            ] {
                let targeted = fig3_curve(community.name, unit, true);
                assert_eq!(targeted.points[0], (0.0, 1.0), "{} {unit}", community.name);
            }
            for unit in ["households", "relations", "resources"] {
                let random = fig3_curve(community.name, unit, false);
                assert_eq!(random.points[0], (0.0, 1.0));
            }
        }
        assert_eq!(fig3().len(), 27);
    }

    #[test]
    fn the_summary_counts_a_node_once_per_layer() {
        // Nodes in 1, 2 and 3 layers: the list is 1, 2, 2, 3, 3, 3.
        let [mean, sd, min, max, median] = layer_count_summary(&[1, 0, 2, 3]).unwrap();
        assert_eq!(mean, 14.0 / 6.0);
        assert!((sd - (10.0f64 / 3.0 / 5.0).sqrt()).abs() < 1e-12);
        assert_eq!((min, max, median), (1.0, 3.0, 2.5));
        assert_eq!(layer_count_summary(&[0, 0]), None);
    }
}
