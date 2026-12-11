//! Java object serialization, the format HubNet's messages travel in: a writer of the objects
//! the server sends and a reader of those clients send, written from the Java Object
//! Serialization Specification (chapter 6, the stream's grammar). The classes are NetLogo's,
//! Scala's and Java's, described as the stream describes them: each one's name, serial
//! version, flags and fields, in the order the stream gives the fields (primitives first, then
//! objects, each by name), as recorded from NetLogo 7.0.4's HubNet server
//! (`crates/logos-native-bridge/tests/data/hubnet-bytes.json`); a few that no recorded model
//! used have their serial versions from the JDK's `serialver` and their fields from `javap`.
//! These names are the protocol's: a client finds its classes by them.

use std::collections::HashMap;
use std::io::{self, Read};

const MAGIC: [u8; 4] = [0xAC, 0xED, 0x00, 0x05];
const TC_NULL: u8 = 0x70;
const TC_REFERENCE: u8 = 0x71;
const TC_CLASSDESC: u8 = 0x72;
const TC_OBJECT: u8 = 0x73;
const TC_STRING: u8 = 0x74;
const TC_ARRAY: u8 = 0x75;
const TC_CLASS: u8 = 0x76;
const TC_BLOCKDATA: u8 = 0x77;
const TC_ENDBLOCKDATA: u8 = 0x78;
const TC_RESET: u8 = 0x79;
const TC_BLOCKDATALONG: u8 = 0x7A;
const TC_LONGSTRING: u8 = 0x7C;
const TC_ENUM: u8 = 0x7E;
const BASE_HANDLE: u32 = 0x7E_0000;

/// A class as a stream describes it.
#[derive(Debug)]
pub(crate) struct Class {
    pub name: &'static str,
    pub uid: i64,
    /// 0x02 serializable, 0x01 with its own `writeObject` (data after its fields), 0x10 an enum.
    pub flags: u8,
    /// Each field's type code (`B C D F I J S Z`, `L` object, `[` array), name, and for an
    /// object or array its type's signature.
    pub fields: &'static [(u8, &'static str, &'static str)],
    pub sup: Option<&'static Class>,
}

macro_rules! class {
    ($id:ident, $name:expr, $uid:expr) => {
        class!($id, $name, $uid, 2, [], None);
    };
    ($id:ident, $name:expr, $uid:expr, $flags:expr, [$($f:expr),*], $sup:expr) => {
        pub(crate) static $id: Class = Class {
            name: $name,
            uid: $uid,
            flags: $flags,
            fields: &[$($f),*],
            sup: $sup,
        };
    };
}

const fn prim(code: u8, name: &'static str) -> (u8, &'static str, &'static str) {
    (code, name, "")
}

const fn obj(name: &'static str, sig: &'static str) -> (u8, &'static str, &'static str) {
    (b'L', name, sig)
}

const fn arr(name: &'static str, sig: &'static str) -> (u8, &'static str, &'static str) {
    (b'[', name, sig)
}

const OPTION_SIG: &str = "Lscala/Option;";
const STRING_SIG: &str = "Ljava/lang/String;";
const OBJECT_SIG: &str = "Ljava/lang/Object;";
const DOUBLE_SIG: &str = "Ljava/lang/Double;";
const POINT_SIG: &str = "Ljava/awt/Point;";

// Java's own.
class!(BYTES, "[B", -5984413125824719648);
class!(FLOATS, "[F", 836686056779680834);
class!(INTS, "[I", 5600894804908749477);
class!(
    LINK_LINES,
    "[Lorg.nlogo.shape.LinkLine;",
    3162078117008250561
);
class!(
    COLOR,
    "java.awt.Color",
    118526816881161077,
    2,
    [
        prim(b'F', "falpha"),
        prim(b'I', "value"),
        obj("cs", "Ljava/awt/color/ColorSpace;"),
        arr("frgbvalue", "[F"),
        arr("fvalue", "[F")
    ],
    None
);
class!(
    POINT,
    "java.awt.Point",
    -5276940640259749850,
    2,
    [prim(b'I', "x"), prim(b'I', "y")],
    None
);
class!(
    PROPERTY_CHANGE,
    "java.beans.PropertyChangeSupport",
    6401253773779951803,
    3,
    [
        prim(b'I', "propertyChangeSupportSerializedDataVersion"),
        obj("children", "Ljava/util/Hashtable;"),
        obj("source", OBJECT_SIG)
    ],
    None
);
class!(
    BOOLEAN,
    "java.lang.Boolean",
    -3665804199014368530,
    2,
    [prim(b'Z', "value")],
    None
);
class!(
    CHARACTER,
    "java.lang.Character",
    3786198910865385080,
    2,
    [prim(b'C', "value")],
    None
);
class!(NUMBER, "java.lang.Number", -8742448824652078965);
class!(
    DOUBLE,
    "java.lang.Double",
    -9172774392245257468,
    2,
    [prim(b'D', "value")],
    Some(&NUMBER)
);
class!(
    INTEGER,
    "java.lang.Integer",
    1360826667806852920,
    2,
    [prim(b'I', "value")],
    Some(&NUMBER)
);

// NetLogo's widgets (`org.nlogo.core`).
class!(
    OBSERVER,
    "org.nlogo.core.AgentKind$Observer$",
    -5406057671390397321
);
class!(
    TURTLE,
    "org.nlogo.core.AgentKind$Turtle$",
    1097257470540057271
);
class!(
    PATCH,
    "org.nlogo.core.AgentKind$Patch$",
    -1070050231087143785
);
class!(LINK, "org.nlogo.core.AgentKind$Link$", 5169946399112440675);
class!(
    BUTTON,
    "org.nlogo.core.Button",
    563332601309693074,
    2,
    [
        prim(b'Z', "disableUntilTicksStart"),
        prim(b'Z', "forever"),
        prim(b'I', "height"),
        prim(b'Z', "oldSize"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("actionKey", OPTION_SIG),
        obj("buttonKind", "Lorg/nlogo/core/AgentKind;"),
        obj("display", OPTION_SIG),
        obj("source", OPTION_SIG)
    ],
    None
);
class!(
    CHOOSEABLE_DOUBLE,
    "org.nlogo.core.ChooseableDouble",
    7881478531543888977,
    2,
    [obj("value", DOUBLE_SIG)],
    None
);
class!(
    CHOOSEABLE_STRING,
    "org.nlogo.core.ChooseableString",
    -3647345822040873485,
    2,
    [obj("value", STRING_SIG)],
    None
);
class!(
    CHOOSEABLE_BOOLEAN,
    "org.nlogo.core.ChooseableBoolean",
    5352832453679260470,
    2,
    [obj("value", "Ljava/lang/Boolean;")],
    None
);
class!(
    CHOOSEABLE_LIST,
    "org.nlogo.core.ChooseableList",
    -8377490412389313484,
    2,
    [obj("value", "Lorg/nlogo/core/LogoList;")],
    None
);
class!(
    CHOOSER,
    "org.nlogo.core.Chooser",
    9217314860440840863,
    2,
    [
        prim(b'I', "currentChoice"),
        prim(b'I', "height"),
        prim(b'Z', "oldSize"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("choices", "Lscala/collection/immutable/List;"),
        obj("display", OPTION_SIG),
        obj("variable", OPTION_SIG)
    ],
    None
);
class!(
    BOUNDED,
    "org.nlogo.core.ConstraintSpecification$BoundedNumericConstraintSpecification",
    -5122165677762482033,
    2,
    [
        obj("defaultValue", DOUBLE_SIG),
        obj("increment", DOUBLE_SIG),
        obj("lowerBound", DOUBLE_SIG),
        obj("upperBound", DOUBLE_SIG)
    ],
    None
);
class!(
    HORIZONTAL,
    "org.nlogo.core.Horizontal$",
    -430390559034676503
);
class!(VERTICAL, "org.nlogo.core.Vertical$", -442602885282145639);
class!(
    INPUT_BOX,
    "org.nlogo.core.InputBox",
    5099020028174944841,
    2,
    [
        prim(b'I', "height"),
        prim(b'Z', "oldSize"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("boxedValue", "Lorg/nlogo/core/BoxedValue;"),
        obj("variable", OPTION_SIG)
    ],
    None
);
class!(
    LOGO_LIST,
    "org.nlogo.core.LogoList",
    9097280517415221744,
    2,
    [obj("v", "Lscala/collection/immutable/Vector;")],
    None
);
class!(
    MONITOR,
    "org.nlogo.core.Monitor",
    4696727816820599000,
    2,
    [
        prim(b'I', "fontSize"),
        prim(b'I', "height"),
        prim(b'Z', "oldSize"),
        prim(b'I', "precision"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("display", OPTION_SIG),
        obj("source", OPTION_SIG),
        obj("units", OPTION_SIG)
    ],
    None
);
class!(
    NUMERIC_INPUT,
    "org.nlogo.core.NumericInput",
    1856899829573931048,
    2,
    [
        prim(b'D', "value"),
        obj("label", "Lorg/nlogo/core/NumericInput$NumericKind;")
    ],
    None
);
class!(
    NUMBER_LABEL,
    "org.nlogo.core.NumericInput$NumberLabel$",
    72164661662902727
);
class!(
    COLOR_LABEL,
    "org.nlogo.core.NumericInput$ColorLabel$",
    -4977507319135191911
);
class!(
    PEN,
    "org.nlogo.core.Pen",
    7725622996692824071,
    2,
    [
        prim(b'I', "color"),
        prim(b'Z', "inLegend"),
        prim(b'D', "interval"),
        prim(b'I', "mode"),
        obj("display", STRING_SIG),
        obj("setupCode", STRING_SIG),
        obj("updateCode", STRING_SIG)
    ],
    None
);
class!(
    PLOT,
    "org.nlogo.core.Plot",
    -3930224136236302862,
    2,
    [
        prim(b'Z', "autoPlotX"),
        prim(b'Z', "autoPlotY"),
        prim(b'I', "height"),
        prim(b'Z', "legendOn"),
        prim(b'Z', "oldSize"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'D', "xmax"),
        prim(b'D', "xmin"),
        prim(b'I', "y"),
        prim(b'D', "ymax"),
        prim(b'D', "ymin"),
        obj("display", OPTION_SIG),
        obj("pens", "Lscala/collection/immutable/List;"),
        obj("setupCode", STRING_SIG),
        obj("updateCode", STRING_SIG),
        obj("xAxis", OPTION_SIG),
        obj("yAxis", OPTION_SIG)
    ],
    None
);
class!(
    SLIDER,
    "org.nlogo.core.Slider",
    -7357937546428928164,
    2,
    [
        prim(b'D', "default"),
        prim(b'I', "height"),
        prim(b'Z', "oldSize"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("constraint", "Lorg/nlogo/core/ConstraintSpecification;"),
        obj("direction", "Lorg/nlogo/core/Direction;"),
        obj("display", OPTION_SIG),
        obj("max", STRING_SIG),
        obj("min", STRING_SIG),
        obj("step", STRING_SIG),
        obj("units", OPTION_SIG),
        obj("variable", OPTION_SIG)
    ],
    None
);
class!(
    STRING_INPUT,
    "org.nlogo.core.StringInput",
    4756392659256613800,
    2,
    [
        prim(b'Z', "multiline"),
        obj("label", "Lorg/nlogo/core/StringInput$StringKind;"),
        obj("value", STRING_SIG)
    ],
    None
);
class!(
    STRING_LABEL,
    "org.nlogo.core.StringInput$StringLabel$",
    -3462863025172469139
);
class!(
    REPORTER_LABEL,
    "org.nlogo.core.StringInput$ReporterLabel$",
    -3530903545107912654
);
class!(
    COMMAND_LABEL,
    "org.nlogo.core.StringInput$CommandLabel$",
    6187174562402768938
);
class!(
    SWITCH,
    "org.nlogo.core.Switch",
    1621174105467015967,
    2,
    [
        prim(b'I', "height"),
        prim(b'Z', "oldSize"),
        prim(b'Z', "on"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("display", OPTION_SIG),
        obj("variable", OPTION_SIG)
    ],
    None
);
class!(
    TEXT_BOX,
    "org.nlogo.core.TextBox",
    -1817078332620193873,
    2,
    [
        prim(b'I', "fontSize"),
        prim(b'I', "height"),
        prim(b'Z', "markdown"),
        prim(b'I', "width"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("backgroundDark", OPTION_SIG),
        obj("backgroundLight", OPTION_SIG),
        obj("display", OPTION_SIG),
        obj("textColorDark", OPTION_SIG),
        obj("textColorLight", OPTION_SIG)
    ],
    None
);
class!(
    UPDATE_MODE,
    "org.nlogo.core.UpdateMode",
    3028032819945508357,
    2,
    [prim(b'I', "save")],
    None
);
class!(
    TICK_BASED,
    "org.nlogo.core.UpdateMode$TickBased$",
    -1362591273495529005,
    2,
    [],
    Some(&UPDATE_MODE)
);
class!(
    CONTINUOUS,
    "org.nlogo.core.UpdateMode$Continuous$",
    -2873880563447544555,
    2,
    [],
    Some(&UPDATE_MODE)
);
class!(
    VIEW,
    "org.nlogo.core.View",
    -4079009779639003135,
    2,
    [
        prim(b'I', "fontSize"),
        prim(b'D', "frameRate"),
        prim(b'I', "height"),
        prim(b'I', "maxPxcor"),
        prim(b'I', "maxPycor"),
        prim(b'I', "minPxcor"),
        prim(b'I', "minPycor"),
        prim(b'D', "patchSize"),
        prim(b'Z', "showTickCounter"),
        prim(b'I', "width"),
        prim(b'Z', "wrappingAllowedInX"),
        prim(b'Z', "wrappingAllowedInY"),
        prim(b'I', "x"),
        prim(b'I', "y"),
        obj("dimensions", "Lorg/nlogo/core/WorldDimensions;"),
        obj("tickCounterLabel", OPTION_SIG),
        obj("updateMode", "Lorg/nlogo/core/UpdateMode;")
    ],
    None
);
class!(NOBODY, "org.nlogo.core.Nobody$", -3059420264830105017);
class!(
    WORLD_DIMENSIONS,
    "org.nlogo.core.WorldDimensions",
    -513124651374773325,
    2,
    [
        prim(b'I', "maxPxcor"),
        prim(b'I', "maxPycor"),
        prim(b'I', "minPxcor"),
        prim(b'I', "minPycor"),
        prim(b'D', "patchSize"),
        prim(b'Z', "wrappingAllowedInX"),
        prim(b'Z', "wrappingAllowedInY")
    ],
    None
);

// HubNet's messages (`org.nlogo.hubnet.protocol`).
class!(
    ACTIVITY_COMMAND,
    "org.nlogo.hubnet.protocol.ActivityCommand",
    0,
    2,
    [obj("content", OBJECT_SIG), obj("tag", STRING_SIG)],
    None
);
class!(
    AGENT_PERSPECTIVE,
    "org.nlogo.hubnet.protocol.AgentPerspectiveMessage",
    5098606360492328758,
    2,
    [arr("bytes", "[B")],
    None
);
class!(
    COMPUTER_INTERFACE,
    "org.nlogo.hubnet.protocol.ComputerInterface",
    1,
    2,
    [
        obj("chooserChoices", "Lscala/collection/mutable/HashMap;"),
        obj("linkShapes", "Lscala/collection/immutable/Seq;"),
        obj("turtleShapes", "Lscala/collection/immutable/Seq;"),
        obj("widgets", "Lscala/collection/immutable/Seq;")
    ],
    None
);
class!(ENTER, "org.nlogo.hubnet.protocol.EnterMessage$", 0);
class!(
    EXIT,
    "org.nlogo.hubnet.protocol.ExitMessage",
    0,
    2,
    [obj("reason", STRING_SIG)],
    None
);
class!(
    HANDSHAKE_SERVER,
    "org.nlogo.hubnet.protocol.HandshakeFromServer",
    1,
    2,
    [
        obj("activityName", STRING_SIG),
        obj(
            "clientInterface",
            "Lorg/nlogo/api/HubNetInterface$ClientInterface;"
        )
    ],
    None
);
class!(
    LOGIN_FAILURE,
    "org.nlogo.hubnet.protocol.LoginFailure",
    0,
    2,
    [obj("content", STRING_SIG)],
    None
);
class!(
    TEXT,
    "org.nlogo.hubnet.protocol.Text",
    0,
    2,
    [
        obj("content", STRING_SIG),
        obj(
            "messageType",
            "Lorg/nlogo/hubnet/protocol/Text$MessageType;"
        )
    ],
    None
);
class!(
    TEXT_CLEAR,
    "org.nlogo.hubnet.protocol.Text$MessageType$CLEAR$",
    -3359167847094010222
);
class!(
    TEXT_TEXT,
    "org.nlogo.hubnet.protocol.Text$MessageType$TEXT$",
    2710699173945632413
);
class!(
    VIEW_UPDATE,
    "org.nlogo.hubnet.protocol.ViewUpdate",
    0,
    2,
    [arr("worldData", "[B")],
    None
);
class!(
    WIDGET_CONTROL,
    "org.nlogo.hubnet.protocol.WidgetControl",
    0,
    2,
    [obj("content", OBJECT_SIG), obj("tag", STRING_SIG)],
    None
);
class!(
    OVERRIDE_MESSAGE,
    "org.nlogo.hubnet.protocol.OverrideMessage",
    0,
    2,
    [prim(b'Z', "clear"), obj("data", OBJECT_SIG)],
    None
);
class!(
    CLEAR_OVERRIDE_MESSAGE,
    "org.nlogo.hubnet.protocol.ClearOverrideMessage$",
    0
);
class!(
    HANDSHAKE_CLIENT,
    "org.nlogo.hubnet.protocol.HandshakeFromClient",
    0,
    2,
    [obj("clientType", STRING_SIG), obj("userId", STRING_SIG)],
    None
);

// The overrides an `OverrideMessage` carries (`org.nlogo.hubnet.mirroring`), each class
// writing its own data: the list's kind of agent and variable, then the agents.
class!(
    OVERRIDE_LIST,
    "org.nlogo.hubnet.mirroring.OverrideList",
    0,
    3,
    [
        prim(b'I', "variable"),
        obj("type", "Lorg/nlogo/hubnet/mirroring/Agent$AgentType;")
    ],
    None
);
class!(
    SEND_OVERRIDE,
    "org.nlogo.hubnet.mirroring.SendOverride",
    0,
    3,
    [obj("overrides", "Lscala/collection/immutable/Map;")],
    Some(&OVERRIDE_LIST)
);
class!(
    CLEAR_OVERRIDE,
    "org.nlogo.hubnet.mirroring.ClearOverride",
    0,
    3,
    [obj("agents", "Lscala/collection/immutable/Seq;")],
    Some(&OVERRIDE_LIST)
);

// NetLogo's shapes (`org.nlogo.shape`).
class!(
    ELEMENT,
    "org.nlogo.shape.Element",
    0,
    2,
    [
        prim(b'Z', "filled"),
        prim(b'Z', "marked"),
        prim(b'Z', "selected"),
        obj("awtColor", "Ljava/awt/Color;")
    ],
    None
);
class!(
    CIRCLE,
    "org.nlogo.shape.Circle",
    0,
    2,
    [
        prim(b'I', "x"),
        prim(b'I', "xDiameter"),
        prim(b'I', "y"),
        prim(b'I', "yDiameter")
    ],
    Some(&ELEMENT)
);
class!(
    CURVE,
    "org.nlogo.shape.Curve",
    0,
    2,
    [
        prim(b'I', "xmax"),
        prim(b'I', "xmin"),
        prim(b'I', "ymax"),
        prim(b'I', "ymin"),
        arr("xcoords", "[I"),
        arr("ycoords", "[I")
    ],
    Some(&ELEMENT)
);
class!(
    POLYGON,
    "org.nlogo.shape.Polygon",
    0,
    2,
    [prim(b'I', "modifiedPointIndex"), prim(b'Z', "notCompleted")],
    Some(&CURVE)
);
class!(
    LINE,
    "org.nlogo.shape.Line",
    0,
    2,
    [
        obj("end", POINT_SIG),
        obj("modifiedPoint", STRING_SIG),
        obj("start", POINT_SIG)
    ],
    Some(&ELEMENT)
);
class!(
    RECTANGLE,
    "org.nlogo.shape.Rectangle",
    0,
    2,
    [
        prim(b'I', "xmax"),
        prim(b'I', "xmin"),
        prim(b'I', "ymax"),
        prim(b'I', "ymin"),
        obj("lowerLeft", POINT_SIG),
        obj("lowerRight", POINT_SIG),
        obj("modifiedPoint", STRING_SIG),
        obj("upperLeft", POINT_SIG),
        obj("upperRight", POINT_SIG)
    ],
    Some(&ELEMENT)
);
class!(
    LINK_LINE,
    "org.nlogo.shape.LinkLine",
    0,
    2,
    [
        prim(b'Z', "visible"),
        prim(b'D', "xcor"),
        arr("dashes", "[F")
    ],
    None
);
class!(
    LINK_SHAPE,
    "org.nlogo.shape.LinkShape",
    0,
    2,
    [
        prim(b'D', "curviness"),
        prim(b'I', "getEditableColorIndex"),
        prim(b'Z', "isRotatable"),
        obj("directionIndicator", "Lorg/nlogo/shape/VectorShape;"),
        arr("lines", "[Lorg/nlogo/shape/LinkLine;"),
        obj("name", STRING_SIG)
    ],
    None
);
class!(
    VECTOR_SHAPE,
    "org.nlogo.shape.VectorShape",
    0,
    2,
    [
        prim(b'I', "editableColorIndex"),
        prim(b'Z', "rotatable"),
        obj("_fgRecolorable", "Lscala/Enumeration$Value;"),
        obj("elementList", "Lscala/collection/mutable/ArrayBuffer;"),
        obj("name", STRING_SIG),
        obj(
            "propertyChangeSupport",
            "Ljava/beans/PropertyChangeSupport;"
        )
    ],
    None
);
class!(
    ENUMERATION,
    "scala.Enumeration",
    8476000850333817230,
    2,
    [
        prim(b'I', "nextId"),
        prim(b'I', "scala$Enumeration$$bottomId"),
        prim(b'I', "scala$Enumeration$$topId"),
        obj("ValueOrdering$module", "Lscala/Enumeration$ValueOrdering$;"),
        obj("ValueSet$module", "Lscala/Enumeration$ValueSet$;"),
        obj("nextName", "Lscala/collection/Iterator;"),
        obj("nmap", "Lscala/collection/mutable/Map;"),
        obj("scala$Enumeration$$vmap", "Lscala/collection/mutable/Map;")
    ],
    None
);
class!(
    RECOLORABLE,
    "org.nlogo.shape.VectorShape$Recolorable$",
    -4198734228527536420,
    2,
    [],
    Some(&ENUMERATION)
);
class!(
    ENUM_VALUE,
    "scala.Enumeration$Value",
    7091335633555234129,
    2,
    [
        obj("$outer", "Lscala/Enumeration;"),
        obj("scala$Enumeration$$outerEnum", "Lscala/Enumeration;")
    ],
    None
);
class!(
    ENUM_VAL,
    "scala.Enumeration$Val",
    -3501153230598116017,
    2,
    [prim(b'I', "i"), obj("name", STRING_SIG)],
    Some(&ENUM_VALUE)
);

// Scala's (`scala`).
class!(OPTION, "scala.Option", -114498752079829388);
class!(
    NONE,
    "scala.None$",
    5066590221178148012,
    2,
    [],
    Some(&OPTION)
);
class!(
    SOME,
    "scala.Some",
    1234815782226070388,
    2,
    [obj("value", OBJECT_SIG)],
    Some(&OPTION)
);
class!(
    TUPLE2,
    "scala.Tuple2",
    142951686315914362,
    2,
    [obj("_1", OBJECT_SIG), obj("_2", OBJECT_SIG)],
    None
);
class!(
    TO_FACTORY,
    "scala.collection.IterableFactory$ToFactory",
    3,
    2,
    [obj("factory", "Lscala/collection/IterableFactory;")],
    None
);
class!(
    PROXY,
    "scala.collection.generic.DefaultSerializationProxy",
    3,
    3,
    [obj("factory", "Lscala/collection/Factory;")],
    None
);
class!(SERIALIZE_END, "scala.collection.generic.SerializeEnd$", 3);
class!(LIST_MODULE, "scala.collection.immutable.List$", 3);
class!(VECTOR_MODULE, "scala.collection.immutable.Vector$", 3);
class!(
    ARRAY_BUFFER_MODULE,
    "scala.collection.mutable.ArrayBuffer$",
    3
);
class!(
    HASH_MAP_FACTORY,
    "scala.collection.mutable.HashMap$DeserializationFactory",
    3,
    2,
    [prim(b'D', "loadFactor"), prim(b'I', "tableLength")],
    None
);
class!(
    MODULE_PROXY,
    "scala.runtime.ModuleSerializationProxy",
    1,
    2,
    [obj("moduleClass", "Ljava/lang/Class;")],
    None
);

/// A stream of objects being written: its bytes, and the handles of what it has written, so
/// a class or a singleton written again is a reference.
pub(crate) struct Out {
    pub bytes: Vec<u8>,
    next: u32,
    classes: HashMap<&'static str, u32>,
    types: HashMap<&'static str, u32>,
    modules: HashMap<&'static str, u32>,
}

impl Out {
    /// A stream from its start: the header Java writes first.
    pub fn new() -> Out {
        Out {
            bytes: MAGIC.to_vec(),
            next: BASE_HANDLE,
            classes: HashMap::new(),
            types: HashMap::new(),
            modules: HashMap::new(),
        }
    }

    /// Takes the bytes written so far, the stream going on after them.
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }

    fn handle(&mut self) -> u32 {
        let h = self.next;
        self.next += 1;
        h
    }

    fn reference(&mut self, h: u32) {
        self.bytes.push(TC_REFERENCE);
        self.bytes.extend_from_slice(&h.to_be_bytes());
    }

    fn utf(&mut self, s: &str) {
        let data = modified_utf8(s);
        self.bytes
            .extend_from_slice(&(data.len() as u16).to_be_bytes());
        self.bytes.extend_from_slice(&data);
    }

    fn class_desc(&mut self, c: &'static Class) {
        if let Some(&h) = self.classes.get(c.name) {
            self.reference(h);
            return;
        }
        self.bytes.push(TC_CLASSDESC);
        self.utf(c.name);
        self.bytes.extend_from_slice(&c.uid.to_be_bytes());
        let h = self.handle();
        self.classes.insert(c.name, h);
        self.bytes.push(c.flags);
        self.bytes
            .extend_from_slice(&(c.fields.len() as u16).to_be_bytes());
        for &(code, name, sig) in c.fields {
            self.bytes.push(code);
            self.utf(name);
            if code == b'L' || code == b'[' {
                match self.types.get(sig) {
                    Some(&h) => self.reference(h),
                    None => {
                        self.bytes.push(TC_STRING);
                        let h = self.handle();
                        self.types.insert(sig, h);
                        self.utf(sig);
                    }
                }
            }
        }
        self.bytes.push(TC_ENDBLOCKDATA);
        match c.sup {
            Some(s) => self.class_desc(s),
            None => self.bytes.push(TC_NULL),
        }
    }

    /// An object's start, its class and handle; its fields' values follow, in the order of
    /// its classes from the topmost, each class's fields in the stream's order.
    pub fn object(&mut self, c: &'static Class) -> u32 {
        self.bytes.push(TC_OBJECT);
        self.class_desc(c);
        self.handle()
    }

    /// A reference to an object written before, by its handle.
    pub fn same(&mut self, h: u32) {
        self.reference(h);
    }

    pub fn null(&mut self) {
        self.bytes.push(TC_NULL);
    }

    pub fn string(&mut self, s: &str) {
        let data = modified_utf8(s);
        if data.len() > 0xFFFF {
            self.bytes.push(TC_LONGSTRING);
            self.handle();
            self.bytes
                .extend_from_slice(&(data.len() as u64).to_be_bytes());
        } else {
            self.bytes.push(TC_STRING);
            self.handle();
            self.bytes
                .extend_from_slice(&(data.len() as u16).to_be_bytes());
        }
        self.bytes.extend_from_slice(&data);
    }

    pub fn int(&mut self, v: i32) {
        self.bytes.extend_from_slice(&v.to_be_bytes());
    }

    pub fn double(&mut self, v: f64) {
        self.bytes.extend_from_slice(&v.to_be_bytes());
    }

    pub fn float(&mut self, v: f32) {
        self.bytes.extend_from_slice(&v.to_be_bytes());
    }

    pub fn boolean(&mut self, v: bool) {
        self.bytes.push(u8::from(v));
    }

    pub fn char16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_be_bytes());
    }

    /// A Scala singleton (a module): its stand-in that names its class, written once and then
    /// referred to.
    pub fn module(&mut self, c: &'static Class) {
        if let Some(&h) = self.modules.get(c.name) {
            self.reference(h);
            return;
        }
        let h = self.object(&MODULE_PROXY);
        self.modules.insert(c.name, h);
        self.bytes.push(TC_CLASS);
        self.class_desc(c);
        self.handle();
    }

    pub fn bytes_array(&mut self, data: &[u8]) {
        self.bytes.push(TC_ARRAY);
        self.class_desc(&BYTES);
        self.handle();
        self.int(data.len() as i32);
        self.bytes.extend_from_slice(data);
    }

    pub fn floats_array(&mut self, data: &[f32]) {
        self.bytes.push(TC_ARRAY);
        self.class_desc(&FLOATS);
        self.handle();
        self.int(data.len() as i32);
        for &v in data {
            self.float(v);
        }
    }

    pub fn ints_array(&mut self, data: &[i32]) {
        self.bytes.push(TC_ARRAY);
        self.class_desc(&INTS);
        self.handle();
        self.int(data.len() as i32);
        for &v in data {
            self.int(v);
        }
    }

    /// An array of objects of class `c` (`[L...;`), its items written by `item`.
    pub fn objects_array(
        &mut self,
        c: &'static Class,
        n: usize,
        mut item: impl FnMut(&mut Out, usize),
    ) {
        self.bytes.push(TC_ARRAY);
        self.class_desc(c);
        self.handle();
        self.int(n as i32);
        for i in 0..n {
            item(self, i);
        }
    }

    /// Primitive data in an object's own written part (a block).
    pub fn block(&mut self, data: &[u8]) {
        if data.len() <= 0xFF {
            self.bytes.push(TC_BLOCKDATA);
            self.bytes.push(data.len() as u8);
        } else {
            self.bytes.push(TC_BLOCKDATALONG);
            self.bytes
                .extend_from_slice(&(data.len() as u32).to_be_bytes());
        }
        self.bytes.extend_from_slice(data);
    }

    pub fn end_block(&mut self) {
        self.bytes.push(TC_ENDBLOCKDATA);
    }

    // The objects HubNet's messages are made of.

    pub fn java_double(&mut self, v: f64) {
        self.object(&DOUBLE);
        self.double(v);
    }

    pub fn java_integer(&mut self, v: i32) {
        self.object(&INTEGER);
        self.int(v);
    }

    pub fn java_boolean(&mut self, v: bool) {
        self.object(&BOOLEAN);
        self.boolean(v);
    }

    pub fn java_char(&mut self, v: char) {
        self.object(&CHARACTER);
        let mut units = [0u16; 2];
        self.char16(v.encode_utf16(&mut units)[0]);
    }

    pub fn none(&mut self) {
        self.module(&NONE);
    }

    pub fn some(&mut self, value: impl FnOnce(&mut Out)) {
        self.object(&SOME);
        value(self);
    }

    pub fn some_string(&mut self, s: Option<&str>) {
        match s {
            Some(s) => self.some(|o| o.string(s)),
            None => self.none(),
        }
    }

    /// A Scala collection through its serialization stand-in: `factory` writes what makes it,
    /// then the count (`None` for one written with an end mark), then the items.
    fn collection(
        &mut self,
        factory: impl FnOnce(&mut Out),
        n: usize,
        known: bool,
        mut item: impl FnMut(&mut Out, usize),
    ) {
        self.object(&PROXY);
        factory(self);
        let count = if known { n as i32 } else { -1 };
        self.block(&count.to_be_bytes());
        for i in 0..n {
            item(self, i);
        }
        if !known {
            self.module(&SERIALIZE_END);
        }
        self.end_block();
    }

    fn iterable_factory(&mut self, module: &'static Class) {
        self.object(&TO_FACTORY);
        self.module(module);
    }

    /// A Scala `List`, written with an end mark.
    pub fn list(&mut self, n: usize, item: impl FnMut(&mut Out, usize)) {
        self.collection(|o| o.iterable_factory(&LIST_MODULE), n, false, item);
    }

    /// A Scala `Vector`, written with its count.
    pub fn vector(&mut self, n: usize, item: impl FnMut(&mut Out, usize)) {
        self.collection(|o| o.iterable_factory(&VECTOR_MODULE), n, true, item);
    }

    /// A Scala `ArrayBuffer`, written with its count.
    pub fn array_buffer(&mut self, n: usize, item: impl FnMut(&mut Out, usize)) {
        self.collection(|o| o.iterable_factory(&ARRAY_BUFFER_MODULE), n, true, item);
    }

    /// A Scala mutable `HashMap`: its load factor and table size (the smallest power of two,
    /// 16 or more, that holds the entries at three quarters full), then its pairs.
    pub fn hash_map(&mut self, n: usize, mut pair: impl FnMut(&mut Out, usize)) {
        let mut table = 16usize;
        while n as f64 > table as f64 * 0.75 {
            table *= 2;
        }
        self.collection(
            |o| {
                o.object(&HASH_MAP_FACTORY);
                o.double(0.75);
                o.int(table as i32);
            },
            n,
            true,
            |o, i| {
                o.object(&TUPLE2);
                pair(o, i);
            },
        );
    }

    /// A NetLogo value: a number, a string, a boolean or a list of them.
    pub fn logo_value(&mut self, v: &Value) {
        match v {
            Value::Number(n) => self.java_double(*n),
            Value::String(s) => self.string(s),
            Value::Boolean(b) => self.java_boolean(*b),
            Value::List(items) => {
                self.object(&LOGO_LIST);
                self.vector(items.len(), |o, i| o.logo_value(&items[i]));
            }
            Value::Nobody => self.module(&NOBODY),
            Value::Nothing => self.null(),
        }
    }
}

/// Java's modified UTF-8: UTF-16 units, 0 in two bytes.
pub(crate) fn modified_utf8(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x0001..=0x007F => out.push(u as u8),
            0x0000 | 0x0080..=0x07FF => {
                out.push(0xC0 | (u >> 6) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                out.push(0xE0 | (u >> 12) as u8);
                out.push(0x80 | ((u >> 6) & 0x3F) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    out
}

fn from_modified_utf8(data: &[u8]) -> String {
    let mut units = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b & 0x80 == 0 {
            units.push(u16::from(b));
            i += 1;
        } else if b & 0xE0 == 0xC0 && i + 1 < data.len() {
            units.push((u16::from(b & 0x1F) << 6) | u16::from(data[i + 1] & 0x3F));
            i += 2;
        } else if i + 2 < data.len() {
            units.push(
                (u16::from(b & 0x0F) << 12)
                    | (u16::from(data[i + 1] & 0x3F) << 6)
                    | u16::from(data[i + 2] & 0x3F),
            );
            i += 3;
        } else {
            break;
        }
    }
    String::from_utf16_lossy(&units)
}

/// A value of NetLogo's as HubNet carries it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    String(String),
    Boolean(bool),
    List(Vec<Value>),
    /// NetLogo's `nobody`.
    Nobody,
    /// Java's null.
    Nothing,
}

/// What a client sent, read from its stream: Java's objects as their class names and fields.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Null,
    Str(String),
    Number(f64),
    Int(i64),
    Bool(bool),
    Char(u16),
    /// An object: its class, its fields by name (all its classes'), and what its own
    /// `writeObject` wrote after them.
    Object {
        class: String,
        fields: Vec<(String, Item)>,
        extra: Vec<Item>,
    },
    Array(Vec<Item>),
    Class(String),
    Enum(String, String),
    Block(Vec<u8>),
}

impl Item {
    pub fn field(&self, name: &str) -> Option<&Item> {
        match self {
            Item::Object { fields, .. } => fields.iter().find(|(n, _)| n == name).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn class(&self) -> Option<&str> {
        match self {
            Item::Object { class, .. } => Some(class),
            _ => None,
        }
    }

    /// The value of NetLogo's this is, when it is one.
    pub fn value(&self) -> Option<Value> {
        Some(match self {
            Item::Null => Value::Nothing,
            Item::Str(s) => Value::String(s.clone()),
            Item::Object { class, .. } if class == DOUBLE.name || class == INTEGER.name => {
                match self.field("value")? {
                    Item::Number(n) => Value::Number(*n),
                    Item::Int(n) => Value::Number(*n as f64),
                    _ => return None,
                }
            }
            Item::Object { class, .. } if class == BOOLEAN.name => match self.field("value")? {
                Item::Bool(b) => Value::Boolean(*b),
                _ => return None,
            },
            Item::Object { class, .. } if class == LOGO_LIST.name => {
                let Item::Object { extra, .. } = self.field("v")? else {
                    return None;
                };
                Value::List(
                    extra
                        .iter()
                        .filter(|i| !matches!(i, Item::Block(_)))
                        .filter(|i| i.module_class() != Some(SERIALIZE_END.name))
                        .map(Item::value)
                        .collect::<Option<_>>()?,
                )
            }
            _ if self.module_class() == Some(NOBODY.name) => Value::Nobody,
            _ => return None,
        })
    }

    /// The class a Scala singleton's stand-in names.
    pub fn module_class(&self) -> Option<&str> {
        match self {
            Item::Object { class, .. } if class == MODULE_PROXY.name => {
                match self.field("moduleClass")? {
                    Item::Class(c) => Some(c),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// A class as read from a stream.
#[derive(Debug, Clone)]
struct ReadClass {
    name: String,
    flags: u8,
    fields: Vec<(u8, String)>,
    sup: Option<Box<ReadClass>>,
}

#[derive(Debug, Clone)]
enum Handle {
    Class(ReadClass),
    Item(Item),
}

/// Reads a client's stream of objects as they come.
pub(crate) struct In<R> {
    from: R,
    handles: Vec<Handle>,
}

fn bad(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

impl<R: Read> In<R> {
    /// A stream from its start, its header read.
    pub fn new(mut from: R) -> io::Result<In<R>> {
        let mut magic = [0u8; 4];
        from.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Err(bad("not a stream of Java objects"));
        }
        Ok(In {
            from,
            handles: Vec::new(),
        })
    }

    fn u8(&mut self) -> io::Result<u8> {
        let mut b = [0u8; 1];
        self.from.read_exact(&mut b)?;
        Ok(b[0])
    }

    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut b = [0u8; N];
        self.from.read_exact(&mut b)?;
        Ok(b)
    }

    fn vec(&mut self, n: usize) -> io::Result<Vec<u8>> {
        if n > 64 << 20 {
            return Err(bad("an object too large"));
        }
        let mut b = vec![0u8; n];
        self.from.read_exact(&mut b)?;
        Ok(b)
    }

    fn utf(&mut self) -> io::Result<String> {
        let n = u16::from_be_bytes(self.take()?) as usize;
        Ok(from_modified_utf8(&self.vec(n)?))
    }

    fn handle(&mut self, h: Handle) -> usize {
        self.handles.push(h);
        self.handles.len() - 1
    }

    fn referred(&mut self) -> io::Result<&Handle> {
        let h = u32::from_be_bytes(self.take()?);
        self.handles
            .get(h.wrapping_sub(BASE_HANDLE) as usize)
            .ok_or_else(|| bad("a reference to nothing"))
    }

    /// The next object of the stream.
    pub fn next(&mut self) -> io::Result<Item> {
        let tc = self.u8()?;
        self.item(tc)
    }

    fn item(&mut self, tc: u8) -> io::Result<Item> {
        Ok(match tc {
            TC_NULL => Item::Null,
            TC_REFERENCE => match self.referred()? {
                Handle::Item(i) => i.clone(),
                Handle::Class(c) => Item::Class(c.name.clone()),
            },
            TC_STRING => {
                let s = self.utf()?;
                self.handle(Handle::Item(Item::Str(s.clone())));
                Item::Str(s)
            }
            TC_LONGSTRING => {
                let n = u64::from_be_bytes(self.take()?) as usize;
                let s = from_modified_utf8(&self.vec(n)?);
                self.handle(Handle::Item(Item::Str(s.clone())));
                Item::Str(s)
            }
            TC_OBJECT => self.object()?,
            TC_CLASS => {
                let c = self
                    .class_desc()?
                    .ok_or_else(|| bad("a class of nothing"))?;
                let item = Item::Class(c.name);
                self.handle(Handle::Item(item.clone()));
                item
            }
            TC_ARRAY => {
                let c = self
                    .class_desc()?
                    .ok_or_else(|| bad("an array of nothing"))?;
                let at = self.handle(Handle::Item(Item::Null));
                let n = i32::from_be_bytes(self.take()?);
                let code = c.name.as_bytes().get(1).copied().unwrap_or(b'L');
                let mut items = Vec::new();
                for _ in 0..n.max(0) {
                    items.push(self.value(code)?);
                }
                let item = Item::Array(items);
                self.handles[at] = Handle::Item(item.clone());
                item
            }
            TC_ENUM => {
                let c = self
                    .class_desc()?
                    .ok_or_else(|| bad("an enum of nothing"))?;
                let at = self.handle(Handle::Item(Item::Null));
                let Item::Str(constant) = self.next()? else {
                    return Err(bad("an enum without its name"));
                };
                let item = Item::Enum(c.name, constant);
                self.handles[at] = Handle::Item(item.clone());
                item
            }
            TC_BLOCKDATA => {
                let n = self.u8()? as usize;
                Item::Block(self.vec(n)?)
            }
            TC_BLOCKDATALONG => {
                let n = u32::from_be_bytes(self.take()?) as usize;
                Item::Block(self.vec(n)?)
            }
            TC_RESET => {
                self.handles.clear();
                self.next()?
            }
            TC_CLASSDESC => {
                let c = self.new_class_desc()?;
                Item::Class(c.name)
            }
            other => return Err(bad(format!("an object of kind {other:#x}"))),
        })
    }

    fn class_desc(&mut self) -> io::Result<Option<ReadClass>> {
        match self.u8()? {
            TC_NULL => Ok(None),
            TC_REFERENCE => match self.referred()? {
                Handle::Class(c) => Ok(Some(c.clone())),
                Handle::Item(_) => Err(bad("a class that is an object")),
            },
            TC_CLASSDESC => self.new_class_desc().map(Some),
            other => Err(bad(format!("a class of kind {other:#x}"))),
        }
    }

    fn new_class_desc(&mut self) -> io::Result<ReadClass> {
        let name = self.utf()?;
        let _uid: [u8; 8] = self.take()?;
        let at = self.handle(Handle::Item(Item::Null));
        let flags = self.u8()?;
        let n = u16::from_be_bytes(self.take()?);
        let mut fields = Vec::new();
        for _ in 0..n {
            let code = self.u8()?;
            let fname = self.utf()?;
            if code == b'L' || code == b'[' {
                // The field's type, which reading doesn't need.
                self.next()?;
            }
            fields.push((code, fname));
        }
        // The class's annotation, up to its end.
        loop {
            match self.u8()? {
                TC_ENDBLOCKDATA => break,
                tc => {
                    self.item(tc)?;
                }
            }
        }
        let mut c = ReadClass {
            name,
            flags,
            fields,
            sup: None,
        };
        self.handles[at] = Handle::Class(c.clone());
        c.sup = self.class_desc()?.map(Box::new);
        self.handles[at] = Handle::Class(c.clone());
        Ok(c)
    }

    fn value(&mut self, code: u8) -> io::Result<Item> {
        Ok(match code {
            b'B' => Item::Int(i64::from(self.u8()? as i8)),
            b'C' => Item::Char(u16::from_be_bytes(self.take()?)),
            b'D' => Item::Number(f64::from_be_bytes(self.take()?)),
            b'F' => Item::Number(f64::from(f32::from_be_bytes(self.take()?))),
            b'I' => Item::Int(i64::from(i32::from_be_bytes(self.take()?))),
            b'J' => Item::Int(i64::from_be_bytes(self.take()?)),
            b'S' => Item::Int(i64::from(i16::from_be_bytes(self.take()?))),
            b'Z' => Item::Bool(self.u8()? != 0),
            _ => self.next()?,
        })
    }

    fn object(&mut self) -> io::Result<Item> {
        let c = self
            .class_desc()?
            .ok_or_else(|| bad("an object of no class"))?;
        let at = self.handle(Handle::Item(Item::Null));
        let mut chain = Vec::new();
        let mut each = Some(&c);
        while let Some(k) = each {
            chain.push(k.clone());
            each = k.sup.as_deref();
        }
        let mut fields = Vec::new();
        let mut extra = Vec::new();
        for k in chain.iter().rev() {
            // The override lists write their own data in place of their fields.
            let own = [&OVERRIDE_LIST, &SEND_OVERRIDE, &CLEAR_OVERRIDE]
                .iter()
                .any(|c| c.name == k.name);
            for (code, name) in k.fields.iter().filter(|_| !own) {
                let v = self.value(*code)?;
                fields.push((name.clone(), v));
            }
            if k.flags & 0x01 != 0 {
                loop {
                    match self.u8()? {
                        TC_ENDBLOCKDATA => break,
                        tc => extra.push(self.item(tc)?),
                    }
                }
            }
        }
        let item = Item::Object {
            class: c.name,
            fields,
            extra,
        };
        self.handles[at] = Handle::Item(item.clone());
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_back_as_written() {
        let mut out = Out::new();
        out.string("NetLogo 7.0.4");
        let values = [
            Value::Number(1.5),
            Value::Boolean(false),
            Value::String("FFR".into()),
            Value::List(vec![
                Value::Number(1.5),
                Value::List(vec![]),
                Value::String("x".into()),
            ]),
        ];
        for v in &values {
            out.logo_value(v);
        }
        let mut read = In::new(&out.bytes[..]).unwrap();
        assert_eq!(read.next().unwrap(), Item::Str("NetLogo 7.0.4".into()));
        for v in &values {
            assert_eq!(read.next().unwrap().value().as_ref(), Some(v));
        }
    }

    #[test]
    fn modified_utf8_as_java_writes_it() {
        assert_eq!(modified_utf8("a\0é"), vec![0x61, 0xC0, 0x80, 0xC3, 0xA9]);
        assert_eq!(from_modified_utf8(&modified_utf8("a\0é€😀")), "a\0é€😀");
    }
}
