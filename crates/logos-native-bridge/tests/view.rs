//! The native bridge's view against NetLogo's: ten conformance models, a model that draws with
//! pens and stamps, one that draws with the gis extension, and small models of links (their
//! shapes, arrowheads and labels) and of the observer's perspective (`watch`, `follow`, `ride`
//! and `reset-perspective`, the subject dying) are set up and run a few iterations at seed 42
//! on both engines (the conformance models' worlds are the same, bit for bit, as the
//! conformance suite shows), and the view NetLogo 7.0.4 draws (`export-view`, as the Java
//! bridge sends it, recorded in `tests/data/views/`) is compared with the native bridge's,
//! pixel by pixel. `LOGOS_VIEW_DIFF=1` writes the native bridge's pictures to the temporary
//! folder.
//!
//! What still differs on links: the arrowhead's size is fitted to pictures at patch sizes 10 to
//! 30, so it is a pixel or two off on thick links; a shape's curviness is not drawn (the links
//! are straight); which side of the link a shape's left line lies on is not checked (the
//! shapes here have their lines on both sides); a link's `stamp` draws only its line (not
//! compared).
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test view -- --ignored record_netlogo_views`
//! (`LOGOS_VIEW_ONLY=name` records one case).

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::protocol::{DataFrame, ViewFrame};
use logos_bridge_client::{Bridge, BridgeConfig};

/// A model, its setup and go commands, and how many iterations of go before the picture.
pub struct Case {
    pub name: &'static str,
    /// The model file under `corpus/conformance-models`, empty for [`DRAWING`], or
    /// `inline:links` and `inline:perspective` for [`LINKS`] and [`PERSPECTIVE`].
    pub path: &'static str,
    pub setup: &'static str,
    pub go: &'static str,
    pub iterations: u32,
}

pub const CASES: &[Case] = &[
    Case {
        name: "fire",
        path: "Sample Models/Earth Science/Fire.nlogox",
        setup: "setup",
        go: "go",
        iterations: 10,
    },
    Case {
        name: "wolf-sheep-predation",
        path: "Sample Models/Biology/Wolf Sheep Predation.nlogox",
        setup: "setup",
        go: "go",
        iterations: 5,
    },
    Case {
        name: "flocking",
        path: "Sample Models/Biology/Flocking.nlogox",
        setup: "setup",
        go: "go",
        iterations: 5,
    },
    Case {
        name: "preferential-attachment",
        path: "Sample Models/Networks/Preferential Attachment.nlogox",
        setup: "setup",
        go: "go",
        iterations: 20,
    },
    Case {
        name: "traffic-basic",
        path: "Sample Models/Social Science/Traffic Basic.nlogox",
        setup: "setup",
        go: "go",
        iterations: 5,
    },
    Case {
        name: "party",
        path: "Sample Models/Social Science/Party.nlogox",
        setup: "setup",
        go: "go",
        iterations: 3,
    },
    Case {
        name: "daisyworld",
        path: "Sample Models/Biology/Daisyworld.nlogox",
        setup: "setup",
        go: "go",
        iterations: 5,
    },
    Case {
        name: "ants",
        path: "Sample Models/Biology/Ants.nlogox",
        setup: "setup",
        go: "go",
        iterations: 10,
    },
    Case {
        name: "termites",
        path: "Sample Models/Biology/Termites.nlogox",
        setup: "setup",
        go: "ask turtles [ go ]",
        iterations: 10,
    },
    Case {
        name: "virus",
        path: "Sample Models/Biology/Virus.nlogox",
        setup: "setup",
        go: "go",
        iterations: 5,
    },
    Case {
        name: "drawing",
        path: "",
        setup: "setup",
        go: "go",
        iterations: 3,
    },
    Case {
        name: "gis-drawing",
        path: "geo:draw-gis.nlogox",
        setup: "setup",
        go: "go",
        iterations: 1,
    },
    Case {
        name: "links",
        path: "inline:links",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "links-moved",
        path: "inline:links",
        setup: "setup",
        go: "go",
        iterations: 3,
    },
    Case {
        name: "links-follow",
        path: "inline:links",
        setup: "setup follow turtle 2",
        go: "go",
        iterations: 1,
    },
    Case {
        name: "link-labels-13",
        path: "inline:link-labels:13:8:8",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "link-labels-20",
        path: "inline:link-labels:20:8:8",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "link-arrows-10",
        path: "inline:link-arrows:10:8:8",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "link-arrows-20",
        path: "inline:link-arrows:20:8:8",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "link-shapes-10",
        path: "inline:link-shapes:10:8:8",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "link-shapes-20",
        path: "inline:link-shapes:20:8:8",
        setup: "setup",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "follow",
        path: "inline:perspective",
        setup: "setup follow turtle 1",
        go: "go",
        iterations: 3,
    },
    Case {
        name: "ride",
        path: "inline:perspective",
        setup: "setup ride turtle 3",
        go: "go",
        iterations: 3,
    },
    Case {
        name: "watch",
        path: "inline:perspective",
        setup: "setup watch turtle 4",
        go: "go",
        iterations: 2,
    },
    Case {
        name: "watch-patch",
        path: "inline:perspective",
        setup: "setup watch patch 3 2",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "watch-link",
        path: "inline:perspective",
        setup: "setup watch link 0 2",
        go: "go",
        iterations: 1,
    },
    Case {
        name: "follow-died",
        path: "inline:perspective",
        setup: "setup follow turtle 1",
        go: "go ask turtle 1 [ die ]",
        iterations: 1,
    },
    Case {
        name: "follow-reset",
        path: "inline:perspective",
        setup: "setup follow turtle 1 go",
        go: "reset-perspective",
        iterations: 1,
    },
    Case {
        name: "halo-follow",
        path: "inline:halo:12:10:10",
        setup: "setup follow turtle 0",
        go: "go",
        iterations: 0,
    },
    Case {
        name: "halo-watch-small",
        path: "inline:halo:12:30:4",
        setup: "setup ask turtle 0 [ set size 0.3 ] watch turtle 0",
        go: "go",
        iterations: 0,
    },
];

/// A model that draws: pens of two sizes across the edges of a world that wraps, a stamp, an
/// erasing pen, patch and turtle labels, and links, one directed and thick.
pub const DRAWING: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[directed-link-breed [ arrows arrow ]
undirected-link-breed [ ropes rope ]
to setup
  clear-all
  ask patches [ set pcolor (pxcor * 3 + pycor) mod 4 * 10 + 3 ]
  create-turtles 6 [
    set color 15 + who * 20
    set size 1.5
    set pen-size 1 + who mod 3
    pen-down
    fd 7
    rt 120
    fd 4
    pen-up
  ]
  ask turtle 0 [ stamp set heading 45 fd 2 ]
  ask turtle 5 [ set pen-mode "erase" set pen-size 4 bk 6 ]
  ask patch 2 2 [ set plabel "hi" set plabel-color yellow ]
  ask turtle 1 [ set label "one" set label-color white ]
  ask turtle 2 [ create-arrow-to turtle 3 [ set thickness 0.3 set color orange ] ]
  ask turtle 4 [ create-rope-with turtle 5 ]
  reset-ticks
end
to go
  ask turtles [ pen-down rt 30 fd 1 ]
  tick
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-10" height="256" showTickCounter="true" patchSize="12.0" fontSize="11" wrappingAllowedY="true" width="256" tickCounterLabel="ticks" maxPycor="10" updateMode="1" maxPxcor="10" minPxcor="-10"></view>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true">
        <point x="150" y="5"></point>
        <point x="40" y="250"></point>
        <point x="150" y="205"></point>
        <point x="260" y="250"></point>
      </polygon>
    </shape>
  </turtleShapes>
  <linkShapes>
    <shape name="default" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
  </linkShapes>
</model>
"#;

/// Directed and undirected links in a world that doesn't wrap: the default shape, a shape of
/// two lines with a smaller arrowhead, a dashed shape, thick and thin links, labels of two
/// colors, a hidden link, a breed's default shape, and ends of two sizes.
pub const LINKS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[directed-link-breed [ arrows arrow ]
undirected-link-breed [ ropes rope ]
to setup
  clear-all
  ask patches [ set pcolor 0.5 + (pxcor + pycor) mod 2 ]
  set-default-shape ropes "dashed"
  create-ordered-turtles 8 [ fd 6 set color gray set shape "circle" ]
  ask turtle 3 [ set size 2.5 ]
  ask turtle 0 [ create-arrow-to turtle 1 [ set color red ] ]
  ask turtle 1 [ create-arrow-to turtle 2 [ set thickness 0.4 set color orange set label "thick" ] ]
  ask turtle 2 [ create-rope-with turtle 3 [ set label "rope" set label-color yellow ] ]
  ask turtle 3 [ create-arrow-to turtle 4 [ set shape "double" set color sky set label 7 ] ]
  ask turtle 4 [ create-rope-with turtle 5 [ set thickness 0.25 ] ]
  ask turtle 5 [ create-arrow-to turtle 6 [ set shape "double" set thickness 0.3 set color lime ] ]
  ask turtle 6 [ create-rope-with turtle 7 [ set color white set shape "default" ] ]
  ask turtle 7 [ create-arrow-to turtle 0 [ set shape "dashed" set color magenta ] ]
  ask turtle 0 [ create-arrow-to turtle 4 [ set label "across" set label-color cyan ] ]
  ask turtle 2 [ create-arrow-to turtle 6 [ set color violet ] ]
  ask turtle 6 [ create-arrow-to turtle 2 [ set color brown hide-link ] ]
  ask turtle 1 [ create-rope-with turtle 5 [ set color yellow ] ]
  reset-ticks
end
to go
  ask turtles [ rt 90 fd 0.5 ]
  tick
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-8" height="272" showTickCounter="true" patchSize="16.0" fontSize="10" wrappingAllowedY="false" width="272" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true">
        <point x="150" y="5"></point>
        <point x="40" y="250"></point>
        <point x="150" y="205"></point>
        <point x="260" y="250"></point>
      </polygon>
    </shape>
    <shape name="circle" rotatable="false" editableColorIndex="0">
      <circle x="0" y="0" marked="true" color="-1920102913" diameter="300" filled="true"></circle>
    </shape>
  </turtleShapes>
  <linkShapes>
    <shape name="default" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
    <shape name="double" curviness="0.0">
      <lines>
        <line x="-0.2" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.0" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.2" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="135" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="165" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
    <shape name="dashed" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="4.0"></dash>
          <dash value="4.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
  </linkShapes>
</model>
"#;

/// The observer's perspective in a world that wraps: patches in bands of color so that a view
/// moved to its subject shows it, turtles that move, and a link.
pub const PERSPECTIVE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  ask patches [ set pcolor 5 + 10 * ((pxcor + 10) mod 7) + (pycor + 10) mod 3 ]
  create-ordered-turtles 5 [ fd 4 set color white set size 2 ]
  ask turtle 0 [ create-link-with turtle 2 [ set color red set thickness 0.2 ] ]
  reset-ticks
end
to go
  ask turtles [ rt 15 fd 1.5 ]
  tick
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-10" height="252" showTickCounter="true" patchSize="12.0" fontSize="10" wrappingAllowedY="true" width="252" tickCounterLabel="ticks" maxPycor="10" updateMode="1" maxPxcor="10" minPxcor="-10"></view>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true">
        <point x="150" y="5"></point>
        <point x="40" y="250"></point>
        <point x="150" y="205"></point>
        <point x="260" y="250"></point>
      </polygon>
    </shape>
  </turtleShapes>
  <linkShapes>
    <shape name="default" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
  </linkShapes>
</model>
"#;

/// Labels on links in ten directions, directed and undirected, on turtles that don't show, in
/// a world 17 patches across (`inline:link-labels:PATCH-SIZE:8:8`).
pub const LINK_LABELS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[directed-link-breed [ arrows arrow ]
undirected-link-breed [ ropes rope ]
to pair [ x0 y0 x1 y1 directed? th ]
  let a 0 let b 0
  crt 1 [ setxy x0 y0 set a self set color black ]
  crt 1 [ setxy x1 y1 set b self set color black ]
  ask a [ ifelse directed? [ create-arrow-to b [ set label "X" set color 3 set thickness th ] ] [ create-rope-with b [ set label "X" set color 3 set thickness th ] ] ]
end
to setup
  clear-all
  pair -7 7 -1 7 false 0
  pair 1 7 7 7 true 0
  pair 7 4 1 4 true 0
  pair -7 5 -7 -1 false 0
  pair -4 5 -4 -1 true 0
  pair -1 -1 -1 5 true 0
  pair 1 1 5 -3 true 0
  pair -7 -4 -5 -4 true 0
  pair -7 -7 5 -7 true 0
  pair 1 -5 7 -5 false 0.5
  reset-ticks
end
to go
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-8" height="170" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="false" width="170" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;

/// Directed links of thickness 0 to 1, ending at turtles of sizes 0.2 to 3 that don't show,
/// for the size and place of the arrowheads (`inline:link-arrows:PATCH-SIZE:8:8`).
pub const LINK_ARROWS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[directed-link-breed [ arrows arrow ]
to pair [ x0 y0 x1 y1 th sz ]
  let a 0 let b 0
  crt 1 [ setxy x0 y0 set a self set shape "empty" ]
  crt 1 [ setxy x1 y1 set b self set shape "empty" set size sz ]
  ask a [ create-arrow-to b [ set color white set thickness th ] ]
end
to setup
  clear-all
  pair -7 7 -1 7 0 1
  pair 1 7 7 7 0 3
  pair -7 3 -1 3 0.2 1
  pair 1 3 7 3 0.5 1
  pair -7 -1 -1 -1 1 1
  pair 2 0 2 -6 0 1
  pair -7 -3 -2 -7 0 1
  pair 5 0 5 -6 0 0.2
  reset-ticks
end
to go
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-8" height="340" showTickCounter="true" patchSize="20.0" fontSize="10" wrappingAllowedY="false" width="340" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="empty" rotatable="false" editableColorIndex="0"></shape>
  </turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;

/// The shape of two lines and the dashed shape of [`LINKS`] at three thicknesses
/// (`inline:link-shapes:PATCH-SIZE:8:8`).
pub const LINK_SHAPES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[directed-link-breed [ arrows arrow ]
to pair [ x0 y0 x1 y1 th sh ]
  let a 0 let b 0
  crt 1 [ setxy x0 y0 set a self set shape "empty" ]
  crt 1 [ setxy x1 y1 set b self set shape "empty" ]
  ask a [ create-arrow-to b [ set color white set thickness th set shape sh ] ]
end
to setup
  clear-all
  pair -7 7 7 7 0 "double"
  pair -7 5 7 5 0.2 "double"
  pair -7 2 7 2 0.5 "double"
  pair -7 -1 7 -1 0 "dashed"
  pair -7 -3 7 -3 0.25 "dashed"
  pair -7 -6 7 -4 0 "dashed"
  reset-ticks
end
to go
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-8" height="340" showTickCounter="true" patchSize="20.0" fontSize="10" wrappingAllowedY="false" width="340" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="empty" rotatable="false" editableColorIndex="0"></shape>
  </turtleShapes>
  <linkShapes>
    <shape name="default" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
    <shape name="double" curviness="0.0">
      <lines>
        <line x="-0.2" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.0" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.2" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="135" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="165" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
    <shape name="dashed" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="4.0"></dash>
          <dash value="4.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
  </linkShapes>
</model>
"#;

/// A turtle that doesn't show on the line between black patches and white ones, for the halo
/// `watch`, `follow` and `ride` draw (`inline:halo:PATCH-SIZE:MAX-PXCOR:MAX-PYCOR`).
pub const HALO: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  ask patches [ set pcolor ifelse-value pxcor < 0 [ black ] [ white ] ]
  crt 1 [ setxy -0.5 0 set size 2 set shape "empty" ]
  reset-ticks
end
to go
end]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-10" height="252" showTickCounter="true" patchSize="12.0" fontSize="10" wrappingAllowedY="true" width="252" tickCounterLabel="ticks" maxPycor="10" updateMode="1" maxPxcor="10" minPxcor="-10"></view>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="empty" rotatable="false" editableColorIndex="0"></shape>
  </turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;

/// An inline model by its case's path: `inline:NAME`, or `inline:NAME:PATCH-SIZE:MAX-PXCOR:
/// MAX-PYCOR` for its world at that patch size and from minus those to those.
pub fn inline_model(path: &str) -> String {
    let mut parts = path["inline:".len()..].split(':');
    let model = match parts.next() {
        Some("links") => LINKS,
        Some("perspective") => PERSPECTIVE,
        Some("link-labels") => LINK_LABELS,
        Some("link-arrows") => LINK_ARROWS,
        Some("link-shapes") => LINK_SHAPES,
        Some("halo") => HALO,
        other => panic!("no inline model {other:?}"),
    };
    let numbers: Vec<u32> = parts.map(|n| n.parse().unwrap()).collect();
    let [ps, x, y] = numbers[..] else {
        return model.to_owned();
    };
    let start = model.find("<view ").unwrap();
    let end = start + model[start..].find('>').unwrap();
    let mut view = model[start..end].to_owned();
    for (name, value) in [
        ("patchSize", format!("{ps}.0")),
        ("width", ((2 * x + 1) * ps).to_string()),
        ("height", ((2 * y + 1) * ps).to_string()),
        ("minPxcor", format!("-{x}")),
        ("maxPxcor", x.to_string()),
        ("minPycor", format!("-{y}")),
        ("maxPycor", y.to_string()),
    ] {
        let at = view.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
        let close = at + view[at..].find('"').unwrap();
        view.replace_range(at..close, &value);
    }
    format!("{}{}{}", &model[..start], view, &model[end..])
}

/// The case's model file: under `corpus/conformance-models`, or, for a path that starts with
/// `geo:`, beside the gis test data in `crates/logos-geo/tests/gis`.
pub fn model_file(case: &Case) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    match case.path.strip_prefix("geo:") {
        Some(file) => root.join("../logos-geo/tests/gis").join(file),
        None => root.join("../../corpus/conformance-models").join(case.path),
    }
}

pub fn recording(case: &Case) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/views")
        .join(format!("{}.png", case.name))
}

/// The commands that bring a model to the picture.
pub fn commands(case: &Case) -> Vec<String> {
    let mut out = vec![format!("random-seed 42 {}", case.setup)];
    out.extend((0..case.iterations).map(|_| case.go.to_owned()));
    out
}

pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(rgba).unwrap();
}

pub fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    (info.width, info.height, buf)
}

/// The view a bridge draws after the case's commands, as its snapshot frame.
pub fn view_from(bridge: &Bridge, case: &Case) -> ViewFrame {
    let ws = match case.path {
        "" => bridge.open_string(DRAWING),
        p if p.starts_with("inline:") => bridge.open_string(&inline_model(p)),
        _ => bridge.open(model_file(case)),
    }
    .expect("open")
    .workspace;
    for c in commands(case) {
        bridge
            .command_with_timeout(ws, &c, Duration::from_secs(120))
            .unwrap_or_else(|e| panic!("{}: {c}: {e}", case.name));
    }
    while bridge.try_data_frame().is_some() {}
    bridge.snapshot(ws, true, false).expect("snapshot");
    loop {
        match bridge.next_data_frame(Duration::from_secs(30)) {
            Some(DataFrame::View(v)) if v.workspace as u64 == ws.0 && v.run == 0 => {
                let _ = bridge.dispose(ws);
                return v;
            }
            Some(_) => {}
            None => panic!("{}: no view frame", case.name),
        }
    }
}

/// How two pictures of the same size differ: the share of pixels whose largest channel
/// difference is over `threshold`, and the mean absolute difference over all channels.
pub fn difference(a: &[u8], b: &[u8], threshold: u8) -> (f64, f64) {
    assert_eq!(a.len(), b.len());
    let pixels = a.len() / 4;
    let mut over = 0usize;
    let mut total = 0u64;
    for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let d = (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap();
        over += usize::from(d > threshold);
        total += (0..3).map(|i| u64::from(p[i].abs_diff(q[i]))).sum::<u64>();
    }
    (
        over as f64 / pixels as f64,
        total as f64 / (pixels * 3) as f64,
    )
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/views/"]
fn record_netlogo_views() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    // `LOGOS_VIEW_ONLY=name` records that case alone.
    let only = std::env::var("LOGOS_VIEW_ONLY").ok();
    for case in CASES {
        if only.as_deref().is_some_and(|n| n != case.name) {
            continue;
        }
        let v = view_from(&bridge, case);
        write_png(&recording(case), v.width, v.height, &v.rgba);
        println!("{}: {}x{}", case.name, v.width, v.height);
    }
    let _ = bridge.shutdown();
}

/// The native bridge's view against the recording, within the tolerance the module's header
/// gives; prints how each case differs.
#[test]
fn views_match_netlogo() {
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let mut report = Vec::new();
    for case in CASES {
        let (width, height, want) = read_png(&recording(case));
        let got = view_from(&bridge, case);
        assert_eq!(
            (got.width, got.height),
            (width, height),
            "{}: the view's size",
            case.name
        );
        let (share, mean) = difference(&got.rgba, &want, 48);
        if std::env::var_os("LOGOS_VIEW_DIFF").is_some() {
            let out = std::env::temp_dir().join(format!("logos-view-{}.png", case.name));
            write_png(&out, got.width, got.height, &got.rgba);
            println!("wrote {}", out.display());
        }
        report.push((case.name, share, mean));
    }
    for (name, share, mean) in &report {
        println!(
            "{name}: {:.2}% of pixels differ by more than 48, mean difference {mean:.2}",
            share * 100.0
        );
    }
    for (name, share, mean) in report {
        assert!(
            share < MAX_SHARE && mean < MAX_MEAN,
            "{name}: {share} {mean}"
        );
    }
}

/// The tolerance: the share of pixels that may differ by more than 48 in a channel, and the
/// mean absolute difference per channel. The ten conformance cases gave at most 1.40% and
/// 1.27 (smoothed edges, the labels' font, the spotlight's ring); with links and the
/// perspective, the thirty cases gave at most 1.44% and 1.81 (the link shapes at patch size
/// 10).
const MAX_SHARE: f64 = 0.02;
const MAX_MEAN: f64 = 2.0;
