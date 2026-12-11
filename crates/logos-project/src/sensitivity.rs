//! The sensitivity vocabulary of a data dictionary: classes, transforms, permission and
//! cluster values, and their defaults. Every name and default lives here, so a change of
//! vocabulary is one edit.
//!
//! The names are plain and vendor-neutral on purpose: another tool can read the same TOML.

/// Defaults, in one place.
pub mod defaults {
    /// The class of a file that has no `[sensitivity]` table, or no `class` in it.
    pub const CLASS: super::Class = super::Class::Unreviewed;
    /// The coarsening grid, in km, when a `coarsen` column gives none. The coarsening grids of
    /// the landscape documents are 1, 5 and 10 km; 10 is the safe default.
    pub const GRID_KM: f64 = 10.0;
    /// The smallest number of source rows a group needs to be kept by `aggregate`.
    pub const MIN_CELL: u32 = 5;
    /// The finest coarsening grid accepted, in km: a finer grid would leave a site almost where
    /// it was. The one minimum, used by `logos-project` and `logos-protect` alike.
    pub const MIN_GRID_KM: f64 = 1.0;
    /// The smallest `min_cell` accepted: 1 would suppress nothing.
    pub const MIN_MIN_CELL: u32 = 2;
    /// The sphere radius, in metres, that turns a grid in km into degrees for geographic
    /// coordinates (the mean Earth radius, IUGG). One degree is this times pi / 180, about
    /// 111195.08 m; the per-degree figure is derived, not stored.
    pub const EARTH_RADIUS_M: f64 = 6371008.8;
    /// The transform of a column that names none.
    pub const TRANSFORM: super::Transform = super::Transform::None;
    /// The permission of a dataset that names none.
    pub const PERMISSION: super::Permission = super::Permission::None;
    /// The cluster rule of a dataset that names none.
    pub const CLUSTER: super::Cluster = super::Cluster::No;
}

macro_rules! vocabulary {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            /// Every value, in the order they are declared.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            /// The word as written in the TOML.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
            pub fn parse(word: &str) -> Option<$name> {
                match word { $($text => Some($name::$variant),)+ _ => None }
            }
            /// The words, for an error message.
            pub fn words() -> String {
                [$($text),+].join(", ")
            }
        }
    };
}

vocabulary! {
    /// How sensitive a dataset or a column is.
    Class {
        Public = "public",
        SiteLocation = "site-location",
        Personal = "personal",
        CommunityControlled = "community-controlled",
        Restricted = "restricted",
        Unreviewed = "unreviewed",
    }
}

vocabulary! {
    /// What is done to a column to make a derived file.
    Transform {
        Drop = "drop",
        Coarsen = "coarsen",
        Pseudonymize = "pseudonymize",
        Aggregate = "aggregate",
        None = "none",
    }
}

vocabulary! {
    /// Whether consultation or permission is on record. Recorded by the person, not decided by
    /// the tool.
    Permission {
        None = "none",
        Pending = "pending",
        Recorded = "recorded",
    }
}

vocabulary! {
    /// May the data be copied to a shared compute cluster.
    Cluster {
        No = "no",
        TransformedOnly = "transformed-only",
        Yes = "yes",
    }
}

/// The one strictness table, least to most strict. `unreviewed` is stricter than
/// `public` (nobody has said it is safe) and milder than any named concern. Other crates import
/// this, or copy it with a test that pins the order.
pub const STRICTNESS_ORDER: [Class; 6] = [
    Class::Public,
    Class::Unreviewed,
    Class::Personal,
    Class::SiteLocation,
    Class::CommunityControlled,
    Class::Restricted,
];

impl Class {
    /// How strict a class is: its place in [`STRICTNESS_ORDER`]. For display and "which is
    /// the strictest word"; gates do not key on it (see
    /// [`DataDictionary::classes_present`](crate::DataDictionary::classes_present)).
    pub fn strictness(self) -> u8 {
        STRICTNESS_ORDER
            .iter()
            .position(|c| *c == self)
            .map_or(0, |i| i as u8)
    }

    /// The stricter of two classes.
    pub fn strictest(self, other: Class) -> Class {
        if other.strictness() > self.strictness() {
            other
        } else {
            self
        }
    }

    /// Raw values of this class never leave the machine or enter a model that ships; only a
    /// transformed derivative may.
    pub fn raw_stays_local(self) -> bool {
        matches!(
            self,
            Class::SiteLocation | Class::Personal | Class::Restricted
        )
    }
}

/// The file-level `[sensitivity]` table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sensitivity {
    /// `None` when the table does not say; the effective class is then [`defaults::CLASS`].
    pub class: Option<Class>,
    /// Whether the data concern, or were collected from or about, Indigenous peoples or lands.
    /// `None` is "not said" (a person has not answered), which is not the same as `false`.
    pub indigenous: Option<bool>,
    pub authority: Option<String>,
    pub contact: Option<String>,
    pub permission: Option<Permission>,
    pub permission_note: Option<String>,
    pub care_statement: Option<String>,
    pub cluster: Option<Cluster>,
    pub withdrawn: bool,
    pub withdrawn_on: Option<String>,
    /// The upload question's answer (`yes`, `no`, `unsure`), kept as it was written.
    pub answer: Option<String>,
    /// A free note, for example why a class was chosen.
    pub note: Option<String>,
}

/// The note written when an upload's answer is anything but a plain "no".
pub const UPLOAD_NOTE: &str = "The person adding this file said it may involve sites or a \
community-governed dataset, or was unsure. Not classified yet: a person has to review it \
(class, whether it is Indigenous data, and any permission) before the file is shared.";

/// The class, and a note, for the answer to the upload question "does this include
/// archaeological sites, or data a community governs?" (`yes`, `no` or `unsure`).
///
/// Only a plain `no` gives `public`. `yes`, `unsure` and anything unexpected give
/// `unreviewed` with a note: the question cannot tell which class applies, and it must never
/// make a file public that someone said may be sensitive. `indigenous` is left unset for the
/// reviewer.
pub fn class_for_upload_answer(answer: &str) -> (Class, Option<&'static str>) {
    match answer.trim().to_ascii_lowercase().as_str() {
        "no" => (Class::Public, None),
        _ => (Class::Unreviewed, Some(UPLOAD_NOTE)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_no_is_public() {
        assert_eq!(class_for_upload_answer("no"), (Class::Public, None));
        for a in ["yes", "unsure", "", "maybe", "YES"] {
            let (c, note) = class_for_upload_answer(a);
            assert_eq!(c, Class::Unreviewed, "{a}");
            assert!(note.is_some());
        }
    }

    #[test]
    fn the_strictness_table_is_pinned() {
        let words: Vec<&str> = STRICTNESS_ORDER.iter().map(|c| c.as_str()).collect();
        assert_eq!(
            words,
            [
                "public",
                "unreviewed",
                "personal",
                "site-location",
                "community-controlled",
                "restricted"
            ]
        );
        for (i, c) in STRICTNESS_ORDER.iter().enumerate() {
            assert_eq!(c.strictness() as usize, i);
        }
        assert_eq!(STRICTNESS_ORDER.len(), Class::ALL.len());
    }

    #[test]
    fn the_shared_constants_are_pinned() {
        assert_eq!(defaults::GRID_KM, 10.0);
        assert_eq!(defaults::MIN_CELL, 5);
        assert_eq!(defaults::MIN_GRID_KM, 1.0);
        assert_eq!(defaults::MIN_MIN_CELL, 2);
        assert_eq!(defaults::EARTH_RADIUS_M, 6371008.8);
        let per_degree = defaults::EARTH_RADIUS_M * std::f64::consts::PI / 180.0;
        assert!((per_degree - 111195.0802).abs() < 1e-3);
    }

    #[test]
    fn vocabularies_round_trip() {
        for c in Class::ALL {
            assert_eq!(Class::parse(c.as_str()), Some(*c));
        }
        assert_eq!(Class::parse("Public"), None);
        assert_eq!(
            Class::words(),
            "public, site-location, personal, community-controlled, restricted, unreviewed"
        );
    }
}
