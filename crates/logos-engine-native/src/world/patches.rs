//! The patches: their columns and the world's reads and writes of a patch's variables.

use super::*;

#[derive(Debug, Clone)]
pub(super) struct Patches {
    pub(super) pcolor: Vars,
    pub(super) plabel: Column<Value>,
    pub(super) plabel_color: Column<Value>,
    pub(super) own: Vec<Vars>,
    /// The two label columns as they are with no label on any patch, shared until a label is
    /// set, so clearing the patches doesn't write them again.
    no_labels: [Column<Value>; 2],
}

impl Patches {
    pub(super) fn new(count: usize, own: usize, empty: &Arc<str>) -> Patches {
        let labels = vec![Value::String(empty.clone()); count];
        let colors = vec![Value::Number(WHITE); count];
        Patches::with_labels(count, own, [labels.into(), colors.into()])
    }

    fn with_labels(count: usize, own: usize, no_labels: [Column<Value>; 2]) -> Patches {
        let [plabel, plabel_color] = no_labels.clone();
        Patches {
            pcolor: Vars::zeros(count),
            plabel,
            plabel_color,
            own: Vars::columns(own, count),
            no_labels,
        }
    }
}

impl World {
    // --- Patches ------------------------------------------------------------------------

    pub fn patch(&self, pxcor: i32, pycor: i32) -> Option<PatchId> {
        self.topology.patch_id(pxcor, pycor)
    }

    pub fn patch_count(&self) -> usize {
        self.topology.patch_count()
    }

    pub fn patch_var(&self, name: &str) -> Option<PatchVar> {
        self.layout.patch_var(name)
    }

    /// The patch variables in NetLogo's order.
    pub fn patch_var_names(&self) -> Vec<&str> {
        PATCH_BUILTINS
            .into_iter()
            .chain(self.layout.patches_own.iter().map(String::as_str))
            .collect()
    }

    /// A patch variable's value when it is a number, read without making a value.
    #[inline(always)]
    pub fn patch_number(&self, id: PatchId, var: PatchVar) -> Option<f64> {
        let i = id.0 as usize;
        match var {
            PatchVar::Pxcor => Some(f64::from(self.topology.patch_coords(id).0)),
            PatchVar::Pycor => Some(f64::from(self.topology.patch_coords(id).1)),
            PatchVar::Pcolor => self.patches.pcolor.number(i),
            PatchVar::Own(v) => self.patches.own[v].number(i),
            PatchVar::Plabel | PatchVar::PlabelColor => None,
        }
    }

    /// A patch variable's column while it holds only numbers, to read many patches from.
    #[inline]
    pub(crate) fn patch_numbers(&self, var: PatchVar) -> Option<&[f64]> {
        let column = match var {
            PatchVar::Own(v) => &self.patches.own[v],
            PatchVar::Pcolor => &self.patches.pcolor,
            _ => return None,
        };
        match column {
            Vars::Numbers(c) => Some(c),
            Vars::Values(_) => None,
        }
    }

    /// The sum of a variable of the patches around `p`, all eight or four, added in their
    /// order. `None` when one of them holds something that isn't a number.
    #[inline]
    pub(crate) fn neighbor_sum(&self, p: PatchId, eight: bool, var: PatchVar) -> Option<f64> {
        let mut ids = [PatchId(0); 8];
        let n = self.neighbors_into(p, eight, &mut ids);
        let mut sum = 0.0;
        if let Some(column) = self.patch_numbers(var) {
            for p in &ids[..n] {
                sum += column[p.0 as usize];
            }
        } else {
            for p in &ids[..n] {
                sum += self.patch_number(*p, var)?;
            }
        }
        Some(sum)
    }

    /// `diffuse`'s writes in one pass over a column of numbers: each patch whose value in `new`
    /// differs from its value in `old` (as `!=` compares them) is set to it. `false`, setting
    /// nothing, unless `var` is a patch's own variable whose column holds only numbers, which
    /// [`World::set_patch`] then sets one by one.
    pub(crate) fn set_changed_patch_numbers(
        &mut self,
        var: PatchVar,
        new: &[f64],
        old: &[f64],
    ) -> bool {
        let PatchVar::Own(v) = var else {
            return false;
        };
        let Vars::Numbers(column) = &mut self.patches.own[v] else {
            return false;
        };
        let column: &mut Vec<f64> = column;
        for ((at, &n), &o) in column.iter_mut().zip(new).zip(old) {
            if n != o {
                *at = n;
            }
        }
        true
    }

    /// Sets a patch's own variable, or its color, to a number, which any value it holds may
    /// become: `false`, changing nothing, for the other built-in variables
    /// ([`World::set_patch`] sets those).
    #[inline(always)]
    pub fn set_patch_number(&mut self, id: PatchId, var: PatchVar, x: f64) -> bool {
        match var {
            PatchVar::Own(v) => {
                self.patches.own[v].set_number(id.0 as usize, x);
                true
            }
            PatchVar::Pcolor => {
                self.patches
                    .pcolor
                    .set_number(id.0 as usize, wrapped_color(x));
                true
            }
            _ => false,
        }
    }

    /// A patch's own variable when it holds something other than a number, read in place:
    /// `None` for a number, or a built-in variable, which [`World::get_patch`] reads.
    #[inline(always)]
    pub(crate) fn patch_value_ref(&self, id: PatchId, var: PatchVar) -> Option<&Value> {
        match var {
            PatchVar::Own(v) => self.patches.own[v].value_ref(id.0 as usize),
            _ => None,
        }
    }

    /// [`World::turtle_value_ref`] of the living turtle in slot `s`.
    #[inline(always)]
    pub(crate) fn turtle_value_ref_in(&self, s: usize, var: TurtleVar) -> Option<&Value> {
        match var {
            TurtleVar::Own(v) => self.turtles.own[v].value_ref(s),
            TurtleVar::BreedOwn(c) => {
                let c = self.own_breed_column(s, c)?;
                self.turtles.breed_own[c].value_ref(s)
            }
            _ => None,
        }
    }

    /// [`World::patch_value_ref`] of a living turtle's own variable.
    #[inline(always)]
    pub(crate) fn turtle_value_ref(&self, who: Who, var: TurtleVar) -> Option<&Value> {
        match (var, self.turtle_slot(who)) {
            (_, Some(s)) => self.turtle_value_ref_in(s, var),
            _ => None,
        }
    }

    pub fn get_patch(&self, id: PatchId, var: PatchVar) -> Value {
        let i = id.0 as usize;
        match var {
            PatchVar::Pxcor => Value::Number(f64::from(self.topology.patch_coords(id).0)),
            PatchVar::Pycor => Value::Number(f64::from(self.topology.patch_coords(id).1)),
            PatchVar::Pcolor => self.patches.pcolor.get(i),
            PatchVar::Plabel => self.patches.plabel[i].clone(),
            PatchVar::PlabelColor => self.patches.plabel_color[i].clone(),
            PatchVar::Own(v) => self.patches.own[v].get(i),
        }
    }

    pub fn set_patch(
        &mut self,
        id: PatchId,
        var: PatchVar,
        value: Value,
    ) -> Result<(), WorldError> {
        self.set_patch_value(id, var, value)
            .map_err(|e| self.named_error(Agent::Patch(id), e))
    }

    pub(super) fn set_patch_value(
        &mut self,
        id: PatchId,
        var: PatchVar,
        value: Value,
    ) -> Result<(), WorldError> {
        let i = id.0 as usize;
        match var {
            PatchVar::Pxcor => return Err(read_only(PATCH_BUILTINS, 0)),
            PatchVar::Pycor => return Err(read_only(PATCH_BUILTINS, 1)),
            PatchVar::Pcolor => self.patches.pcolor.set(i, color("PCOLOR", value)?),
            PatchVar::Plabel => self.patches.plabel[i] = value,
            PatchVar::PlabelColor => self.patches.plabel_color[i] = color("PLABEL-COLOR", value)?,
            PatchVar::Own(v) => self.patches.own[v].set(i, value),
        }
        Ok(())
    }

    /// `clear-patches`: every patch back to black with no label and its variables 0.
    pub fn clear_patches(&mut self) {
        let (count, own) = (self.topology.patch_count(), self.layout.patches_own.len());
        let no_labels = &self.patches.no_labels;
        // A world of another size has columns of its own.
        self.patches = if no_labels[0].len() == count {
            Patches::with_labels(count, own, no_labels.clone())
        } else {
            Patches::new(count, own, &self.empty)
        };
    }
}
