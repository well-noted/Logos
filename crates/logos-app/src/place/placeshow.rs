//! A place model shows its data once it has it. After a download the model's code reads the elevation and the rain
//! (`elevmodel`, `logos_capabilities::rainmodel`); this module makes the rest of the model say so:
//!
//! * the Info text no longer says "The world holds no land data yet" but names what the world holds;
//! * the Interface gets a monitor and a plot of the rain (the elevation is on the 2D view itself, which `load-elevation`
//!   shades by height).
//!
//! One undoable edit; running it again changes nothing.

use std::path::Path;

use logos_nlogox::Nlogox;

use crate::session::{AppResult, Sessions};

/// The paragraph the new-place model starts with (`newplace::info_text`): replaced once the world holds data.
const NO_DATA_START: &str = "The world holds no land data yet";
/// Opens the paragraph this module writes, so a second run finds it.
const HOLDS: &str = "The world holds real land data:";

/// The Info text with the "no land data" paragraph replaced by what the world holds. Text without that paragraph (an author's
/// own Info, or one already updated) is returned as it is.
pub fn info_with_data(info: &str, elevation: bool, rain: bool) -> String {
    if info.contains(HOLDS) || (!elevation && !rain) {
        return info.to_string();
    }
    let Some(start) = info.find(NO_DATA_START) else {
        return info.to_string();
    };
    // The paragraph runs to the next blank line, or to the end.
    let end = info[start..]
        .find("\n\n")
        .map(|i| start + i)
        .unwrap_or(info.len());
    let mut s = String::from(HOLDS);
    s.push('\n');
    if elevation {
        s.push_str(
            "\n* **Elevation**, the height of the land in meters, one value for each patch, in the patch variable `elevation`. \
             The 2D view is shaded by it (dark is low, light is high), and the 3D view's Height menu lists it.\n",
        );
    }
    if rain {
        s.push_str(
            "\n* **Rain**, the millimeters that fall in a year, in the patch variable `rain`. The series is for the whole place, \
             so every patch holds the same value; the monitor and the plot on the Interface show it.\n",
        );
    }
    s.push_str("\nWater and land cover are not part of this world yet.");
    let mut out = String::with_capacity(info.len() + s.len());
    out.push_str(&info[..start]);
    out.push_str(&s);
    out.push_str(&info[end..]);
    // The roads and lakes section (`roadlake`) may have been written first: then water is part of this world.
    if out.contains("## Roads and lakes") {
        out = out.replace(
            "Water and land cover are not part of this world yet.",
            "Land cover is not part of this world yet.",
        );
    }
    out
}

const MONITOR_NAME: &str = "Rain (mm per year)";

/// Where the rain widgets go: under the setup and go buttons, left of the view, which the new-place model puts at x = 210.
const X: i32 = 10;
const MONITOR_Y: i32 = 60;
const PLOT_Y: i32 = 130;

fn has_widget(n: &Nlogox, kind: &str, display: &str) -> bool {
    n.widgets()
        .iter()
        .any(|e| e.name == kind && n.attribute_value(e, "display").as_deref() == Some(display))
}

fn monitor_xml() -> String {
    format!(
        r#"<monitor x="{X}" precision="1" y="{MONITOR_Y}" height="60" fontSize="11" width="190" display="{MONITOR_NAME}">mean [ rain ] of patches</monitor>"#
    )
}

fn plot_xml() -> String {
    format!(
        r#"<plot x="{X}" autoPlotX="true" yMax="10.0" autoPlotY="true" y="{PLOT_Y}" xMin="0.0" height="160" legend="false" xMax="10.0" yMin="0.0" width="190" display="Rain over time (mm per year)">
  <setup></setup>
  <update></update>
  <pen interval="1.0" mode="0" display="rain" color="-13345367" legend="false">
    <setup></setup>
    <update>plot mean [ rain ] of patches</update>
  </pen>
</plot>"#
    )
}

/// Applies the changes to one model. Returns whether the text changed.
pub fn show(n: &mut Nlogox, elevation: bool, rain: bool) -> Result<bool, String> {
    let before = n.text().to_string();
    let info = n.info().map_err(|e| e.to_string())?;
    let updated = info_with_data(&info, elevation, rain);
    if updated != info {
        n.set_info(&updated).map_err(|e| e.to_string())?;
    }
    if rain {
        if !has_widget(n, "monitor", MONITOR_NAME) {
            n.add_widget(&monitor_xml()).map_err(|e| e.to_string())?;
        }
        if !has_widget(n, "plot", "Rain over time (mm per year)") {
            n.add_widget(&plot_xml()).map_err(|e| e.to_string())?;
        }
    }
    Ok(n.text() != before)
}

/// What the model's folder holds: the elevation file and the rain series.
pub fn folder_has(folder: &Path) -> (bool, bool) {
    (
        folder.join("data").join("elevation.asc").is_file(),
        folder
            .join("data")
            .join("series")
            .join("rain-monthly.csv")
            .is_file(),
    )
}

/// The open model shows the data its folder holds. Nothing changes for a model that is not saved or whose folder has none.
pub fn show_place_data(sessions: &Sessions, id: u64) -> AppResult<bool> {
    let path = sessions.get(id)?.path.clone();
    let Some(folder) = path.parent().filter(|d| d.is_dir() && path.is_absolute()) else {
        return Ok(false);
    };
    let (elevation, rain) = folder_has(folder);
    if !elevation && !rain {
        return Ok(false);
    }
    let mut changed = false;
    sessions.edit_as(id, "user", &mut |n: &mut Nlogox| {
        changed = show(n, elevation, rain)?;
        Ok("Showed the place's data in the model".to_owned())
    })?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "## Name\n\nA blank world on a real place.\n\nThe world holds no land data yet: no elevation, water or land cover. Those come later, from the place's own data.\n";

    #[test]
    fn the_no_data_paragraph_is_replaced_once() {
        let a = info_with_data(INFO, true, true);
        assert!(!a.contains(NO_DATA_START), "{a}");
        assert!(a.contains("**Elevation**") && a.contains("**Rain**"), "{a}");
        assert!(a.starts_with("## Name\n\nA blank world"));
        assert_eq!(info_with_data(&a, true, true), a);
        assert_eq!(info_with_data(INFO, false, false), INFO);
        let e = info_with_data(INFO, true, false);
        assert!(
            e.contains("**Elevation**") && !e.contains("**Rain**"),
            "{e}"
        );
    }

    #[test]
    fn an_authors_own_info_is_left_alone() {
        assert_eq!(info_with_data("My notes.\n", true, true), "My notes.\n");
    }

    const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[to setup\n  clear-all\n  reset-ticks\nend\n]]></code>\n  <widgets>\n    <button x=\"10\" y=\"10\" height=\"40\" disableUntilTicks=\"false\" forever=\"false\" kind=\"Observer\" width=\"90\">setup</button>\n  </widgets>\n  <info><![CDATA[The world holds no land data yet: none.\n]]></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n";

    #[test]
    fn rain_gets_a_monitor_and_a_plot_once() {
        let mut n = Nlogox::parse(MODEL).unwrap();
        assert!(show(&mut n, false, true).unwrap());
        let widgets = n.widgets();
        assert!(widgets.iter().any(|e| e.name == "monitor"));
        assert!(widgets.iter().any(|e| e.name == "plot"));
        assert!(n.info().unwrap().contains("**Rain**"));
        let again = n.text().to_string();
        assert!(!show(&mut n, false, true).unwrap());
        assert_eq!(n.text(), again);
        assert_eq!(n.widgets().len(), 3);
    }

    #[test]
    fn without_rain_no_widget_is_added() {
        let mut n = Nlogox::parse(MODEL).unwrap();
        show(&mut n, true, false).unwrap();
        assert_eq!(n.widgets().len(), 1);
    }
}
