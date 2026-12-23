//! The Bookshelf library contains functions to read and write
//! GSRC bookshelf format circuits descriptions.  This is a
//! fairly simple text format used in many academic research
//! projects.
//!
//! The BookshelfCircuit struct contains vectors of cells,
//! and nets.  Cells contain PinInstnaces (the actual
//! pin itself, with links to the parent cell and parent net).
//! Nets contain PinRefs, which indicate the cell that a
//! pin belongs to, along with the index into the list of
//! pins on that cell.
//!
//! Usize variables are used to index into the vectors.  The
//! BookshelfCircuit structure also contains hash maps, enabling
//! a lookup for the cell or net index from a string name.
//!
//! The library utilizes metapartition -- to construct
//! hypergraphs for a portion of a circuit, as needed.
extern crate libc;
use libc::c_char;
// use pstools::bbox::BBox;
// use bbox::BBox;
use std::cmp;
use std::collections::HashMap;
use std::ffi::CStr;

use scan_fmt::scan_fmt;
use sscanf::sscanf;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::BufWriter;
use std::io::Error;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;

use pstools::PSTool;
// Have bbox as a module now....
pub mod bbox;
use bbox::BBox;
use bbox::Point;

use serde::Deserialize;
use serde_json;

const LDBG: bool = false;

// mod crate::bbox;
// mod point;
// use pstools::bbox;
// use pstools::point;
// use crate::bbox;
// use crate::point;
// use crate::bbox::BBox;
// use crate::point::Point;

//use point::Point as Point;
//use crate::bbox::BBox as BBox;

// use crate::point;

use pstools;
use scanf;
use std::fmt;

use hypergraph::hypergraph;
use lineio::LineIO;
use metapartition;

/// PinInstances are in the vector for the cells.
#[derive(Clone)]
pub struct PinInstance {
    pub name: String,
    pub dx: f32,
    /// Delta from lower left corner of a cell
    pub dy: f32,
    /// Delta from lower left corner
    pub parent_cell: usize,
    /// Index for the parent cell
    pub parent_net: usize,
    pub details: Vec<PinDetail>,
}

/// PinDetail has the original (non-rotated/translated)
/// locations for each pin of a cell.  There may be multiple
/// electrically equivalent pins; one of these is promoted
/// and set for the cell itself.  
#[derive(Copy, Clone)]
pub struct PinDetail {
    pub dx: f32,
    pub dy: f32,
}

// PinRefs are in the vector for the nets
#[derive(Copy, Clone)]
pub struct PinRef {
    pub parent_cell: usize,
    pub index: usize,
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Orientation {
    N,
    S,
    E,
    W,
    FN,
    FS,
    FE,
    FW,
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Celltype {
    Cell,
    Macro,
    Softmacro,
    Pad,
    Group,
    Fill,
}

impl Default for Celltype {
    fn default() -> Celltype {
        Celltype::Cell
    }
}

impl fmt::Display for Orientation {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Orientation::N => write!(f, "N"),
            Orientation::S => write!(f, "S"),
            Orientation::E => write!(f, "E"),
            Orientation::W => write!(f, "W"),
            Orientation::FN => write!(f, "FN"),
            Orientation::FS => write!(f, "FS"),
            Orientation::FE => write!(f, "FE"),
            Orientation::FW => write!(f, "FW"),
            // _ => write!(f, "x"),
        }
    }
}

impl Orientation {
    pub fn new() -> Orientation {
        Orientation::N
    }
    pub fn from_string(s: &String) -> Orientation {
        match s.to_uppercase().as_str() {
            "N" => return Orientation::N,
            "S" => return Orientation::S,
            "E" => return Orientation::E,
            "W" => return Orientation::W,
            "FN" => return Orientation::FN,
            "FS" => return Orientation::FS,
            "FE" => return Orientation::FE,
            "FW" => return Orientation::FW,
            _ => {
                println!("Unrecognized orientation {}", s);
            }
        }
        Orientation::N
    }
}

pub struct AltSize {
    pub w: f32,
    pub h: f32,
}

/// Some blocks and macros are soft, and can be
/// resized.  Within a cell structure, the W and H
/// fields are the size of any fixed instance,
/// but it's possible to swap these out for
/// alternative dimensions.
///
/// If the block is not marked soft, then the
/// sizes listed within the alt_sizes vector are the
/// only ones available.  If the block is soft, the
/// width and height of the orignal block (which is
/// the required area) can be used to generate
/// alternate sizes for the block.
///
/// In the kujenga floor planner, an incoming block
/// may have multiple sizes.  This allows reading in
/// of a block packing file using the bookshelf circuit
/// structure, and then generating a variety of block
/// sizes when the floor planner runs.
pub struct SoftSize {
    pub soft: bool,
    pub min_aspect: f32,
    pub max_aspect: f32,
    pub alt_sizes: Vec<AltSize>,
}

// impl Default for Cell {
//     fn default() -> Cell {
//         Cell {
//             name: "".to_string(),
//             w: 0.0,
//             h: 0.0,
//             original_h: 0.0,
//             original_w: 0.0,
//             min_aspect: 1.0,
//             max_aspect: 1.0,
//             pins: Vec::new(),
//             celltype: Celltype::Cell,
//             soft: None,
//             fixed_location: None,
//             can_rotate: false,
//             tag: 0,
//             tag2: 0,
//             aux: 0.0,
//             contents: Vec::new(),
//         }
//     }
// }

// Seems like default values are not happening as expected?
// Whatever, man.
use derivative::Derivative;
#[derive(Derivative)]
#[derive(Default)]
pub struct Cell {
    pub name: String,
    pub w: f32,
    pub h: f32,
    /// The original size is assuming a non-rotated
    /// orientation.  When a cell is reoriented,
    /// we update the w and h fields (using the original
    /// native h and w), and also change the dx and dy
    /// of pins as necessary
    #[derivative(Default(value = "0.0"))]
    pub original_w: f32,
    #[derivative(Default(value = "0.0"))]    
    pub original_h: f32,
    #[derivative(Default(value = "1.0"))]    
    pub min_aspect: f32, // Limits of aspect ratios
    #[derivative(Default(value = "1.0"))]
    pub max_aspect: f32,
    // pub x: f32,
    // pub y: f32,
    #[derivative(Default(value = "Vec::new()"))]        
    pub pins: Vec<PinInstance>,
    #[derivative(Default(value = "Celltype::Cell"))]        
    pub celltype: Celltype,
    // pub terminal: bool,
    #[derivative(Default(value = "None"))]    
    pub soft: Option<SoftSize>,
    #[derivative(Default(value = "None"))]        
    pub fixed_location: Option<Point>,
    // pub is_macro: bool,
    // pub is_soft: bool,
    #[derivative(Default(value = "false"))]        
    pub can_rotate: bool,
    /// Used to mark cells for display as needed.  Second tag just in case,
    /// and an auxilary float
    #[derivative(Default(value = "0"))]
    pub tag: usize,
    #[derivative(Default(value = "0"))]
    pub tag2: usize,
    #[derivative(Default(value = "0"))]
    pub aux: f32,
    #[derivative(Default(value = "Vec::new()"))]
    pub contents: Vec<usize> // Elements contained with this, if a group.
}

impl Cell {
    pub fn area(&self) -> f32 {
        self.h * self.w
    }
    pub fn is_macro(&self) -> bool {
        self.celltype == Celltype::Macro || self.celltype == Celltype::Softmacro
    }
    pub fn is_cell(&self) -> bool {
        self.celltype == Celltype::Cell
    }
    pub fn is_pad(&self) -> bool {
        self.celltype == Celltype::Pad
    }
    pub fn in_fill(&self) -> bool {
        self.celltype == Celltype::Fill
    }
    pub fn is_group(&self) -> bool {
        self.celltype == Celltype::Group
    }
}

pub struct Net {
    pub name: String,
    pub pins: Vec<PinRef>,
    pub weight: f32,
    pub fixed: bbox::BBox,
}

pub struct Macro {
    pub name: String,
    pub w: f32,
    pub h: f32,
    pub x: f32,
    pub y: f32,
    pub pins: Vec<PinInstance>,
}

// use crate::bbox::BBox as BBox;
// use crate::point::Point as Point;
pub struct Row {
    pub name: String,
    pub bounds: BBox,
    pub site_spacing: f32,
}
pub struct Testme {
    pub p: Point,
    pub v: f32,
}

/// A BookshelfCircuit contains the specifications for a
/// circuit design -- cells, nets, and so on.  Cell positions
/// are located in the cellpos field, and not directly with
/// the cell, as they change often.  refpos is similar to
/// cellpos, and provides reference point information (for
/// use in tracking abstract-to-legal placements, or in
/// comparing two different placements of the same circuit).
///
/// Cells and nets each have a unique ID (the index into
/// the cells and nets arrays, respectively).  The BookshelfCircuit
/// struct also has maps for finding the index of any text-named
/// cell or net.
///
/// A notes field is included (for annotations that would appear
/// in an output .pl file, or on a visual rendering of the circuit).
/// Initial notes are created with the files are read in (aux file name,
/// and the .pl file name).
/// Command line arguments, date, and so on, are also reasonable notes to
/// add.
pub struct BookshelfCircuit {
    pub counter: i32,
    pub name: String,
    pub cells: Vec<Cell>,
    pub cellpos: Vec<Point>,
    /// Optional cell coloring scheme.  If present, each cell/macro
    /// will be colored based on the index -- will need to implement
    /// a basic color selection mechanism.
    pub cell_color: Option<Vec<usize>>,
    /// Optional reference position
    pub refpos: Option<Vec<Point>>,
    pub orient: Vec<Orientation>,
    pub nets: Vec<Net>,
    pub macros: Vec<Macro>,
    pub rows: Vec<Row>,
    pub cell_map: HashMap<String, usize>,
    pub net_map: HashMap<String, usize>,
    pub macro_map: HashMap<String, usize>,
    /// Notes is a string vector, which can have information added to it
    /// as processing progresses.  The notes will be embedded into the
    /// output PL files, the SHARPs, PostScript displays, and so on
    pub notes: Vec<String>,
    /// Step size in the horizontal and vertical directions
    pub unit_x: f32,
    pub unit_y: f32,
    pub num_macros: usize,
    pub num_terminals: usize,
    pub num_cells: usize,
    /// Easy access row height
    pub row_height: f32,
    pub is_blockpacking: bool,
    pub postscript_display: PostscriptDisplay,
    pub layers: usize,
}

fn default_false() -> bool {
    false
}
fn default_true() -> bool {
    true
}
fn default_black() -> Vec<f32> {
    vec![0.0, 0.0, 0.0]
}

fn default_blue() -> Vec<f32> {
    vec![0.3, 0.3, 1.0]
}

fn default_red() -> Vec<f32> {
    vec![1.0, 0.0, 0.0]
}

fn default_grey() -> Vec<f32> {
    vec![0.2, 0.2, 0.2]
}

fn default_underlay() -> Vec<f32> {
    vec![0.8, 1.0, 0.8]
}

fn default_font_size() -> f32 {
    10.0
}

fn default_note_font_size() -> f32 {
    12.0
}

fn default_custom() -> Option<Vec<Vec<f32>>> {
    None
}

fn default_font() -> String {
    "Helvetica".to_string()
}

fn default_border() -> f32 {
    20.0
}

fn default_cell_line_weight() -> f32 {
    0.5
}

fn default_macro_line_weight() -> f32 {
    2.0
}

fn default_none() -> Option<usize> {
    None
}

fn default_nets() -> Option<Vec<String>> {
    None
}

#[derive(Deserialize, Clone)]
pub struct PostscriptDisplay {
    #[serde(default = "default_true")]
    /// Display cells
    pub display_cells: bool,

    #[serde(default = "default_false")]
    /// Display cell pins
    pub display_cell_pins: bool,

    #[serde(default = "default_true")]
    /// Display macros
    pub display_macros: bool,

    #[serde(default = "default_false")]
    /// Display macro pins
    pub display_macro_pins: bool,

    #[serde(default = "default_false")]
    /// Fill the cells.  If selected, cells will be outlined in black    
    pub fill_cells: bool,

    #[serde(default = "default_false")]
    /// Fill macro cells.  If selected, macros will be outlined in black
    pub fill_macros: bool,

    #[serde(default = "default_cell_line_weight")]
    /// Cell line weight
    pub cell_line_weight: f32,

    #[serde(default = "default_macro_line_weight")]
    /// Macro block line weight
    pub macro_line_weight: f32,

    // #[serde(default = "default_false")]
    // /// Display colorized boxes
    // pub color_cells: bool,
    #[serde(default = "default_false")]
    /// Labels on cells
    pub cell_labels: bool,

    #[serde(default = "default_true")]
    /// Labels on macros
    pub macro_labels: bool,

    #[serde(default = "default_false")]
    /// Movement from prior position
    pub movement: bool,

    #[serde(default = "default_true")]
    /// Display terminals
    pub terminals: bool,

    #[serde(default = "default_true")]
    /// Display the log information
    pub notes: bool,

    #[serde(default = "default_true")]
    /// Box around the placement, and the interior rows
    pub boundingbox: bool,

    #[serde(default = "default_false")]
    /// Draw the rows
    pub rows: bool,

    #[serde(default = "default_blue")]
    /// Color for macro blocks
    pub macro_color: Vec<f32>,

    #[serde(default = "default_grey")]
    /// Color for cells
    pub cell_color: Vec<f32>,

    #[serde(default = "default_font_size")]
    /// Font size for cells and macros
    pub font_size: f32,

    #[serde(default = "default_note_font_size")]
    /// Font size for notes
    pub note_font_size: f32,

    #[serde(default = "default_font")]
    /// Font for text
    pub font: String,

    #[serde(default = "default_false")]
    /// Display statistics for the design
    pub stats: bool,

    #[serde(default = "default_true")]
    /// Underlay beneath all objects; to highlight dead space and gaps
    pub underlay: bool,

    #[serde(default = "default_underlay")]
    /// Color for the underlay
    pub underlay_color: Vec<f32>,

    #[serde(default = "default_border")]
    /// Border in pixels to put around the placement
    pub border: f32,

    #[serde(default = "default_false")]
    /// Color based on cell tags
    pub color_tag: bool,

    #[serde(default = "default_custom")]
    /// Custom colors for every placeable object
    pub custom_color: Option<Vec<Vec<f32>>>,

    #[serde(default = "default_none")]
    /// Layer to display, or all if not set
    pub display_layer: Option<usize>,

    #[serde(default = "default_nets")]
    /// Nets to display
    pub display_nets: Option<Vec<String>>,
}

// use std::error::Error;

impl PostscriptDisplay {
    pub fn new() -> PostscriptDisplay {
        PostscriptDisplay {
            display_cells: true,
            display_cell_pins: false,
            display_macros: true,
            display_macro_pins: false,
            fill_cells: false,
            fill_macros: false,
            cell_line_weight: default_cell_line_weight(),
            macro_line_weight: default_macro_line_weight(),
            cell_labels: false,
            macro_labels: true,
            font: "Helvetica".to_string(),
            movement: false,
            terminals: true,
            notes: true,
            boundingbox: true,
            rows: false,
            macro_color: vec![0.2, 0.5, 0.5],
            cell_color: vec![0.3, 0.4, 0.5],
            font_size: 12.0,
            note_font_size: 14.0,
            stats: false,
            underlay: true,
            underlay_color: default_underlay(),
            border: default_border(),
            color_tag: false,
            custom_color: None,
            display_layer: None,
            display_nets: None,
        }
    }
    pub fn from_json(json_file: &String) -> Result<PostscriptDisplay, Box<dyn std::error::Error>> {
        let f = File::open(json_file)?;
        let reader = BufReader::new(f);
        let disp: PostscriptDisplay = serde_json::from_reader(reader)?;

        Ok(disp)
    }
}

/// WlCalc contains information needed for fast wire length
/// calculations
pub struct WlCalc {
    pub marked_nets: MarkList,
}

impl WlCalc {
    pub fn new(bc: &BookshelfCircuit) -> WlCalc {
        WlCalc {
            marked_nets: MarkList::new(bc.nets.len()),
        }
    }
    pub fn add_cells(&mut self, bc: &BookshelfCircuit, cells: &Vec<usize>) {
        for c in cells {
            for p in &bc.cells[*c].pins {
                self.marked_nets.mark(p.parent_net);
            }
        }
    }
    pub fn clear(&mut self) {
        self.marked_nets.clear();
    }
    pub fn wl(&self, bc: &BookshelfCircuit) -> f32 {
        let mut total = 0.0;
        for n in &self.marked_nets.list {
            total = total + bc.net_wl(&bc.nets[*n]);
        }

        total
    }
}

impl fmt::Display for BookshelfCircuit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "name {} cells, {} nets, core {}, HPWL {}",
            self.cells.len(),
            self.nets.len(),
            self.core(),
            self.wl()
        )
    }
}

impl BookshelfCircuit {
    pub fn new() -> BookshelfCircuit {
        let bc = BookshelfCircuit {
            counter: 0,
            name: "bookshelf_circuit".to_string(),
            cells: Vec::new(),
            cellpos: Vec::new(),
            cell_color: None,
            refpos: None,
            orient: Vec::new(),
            nets: Vec::new(),
            macros: Vec::new(),
            rows: Vec::new(),
            cell_map: HashMap::new(),
            net_map: HashMap::new(),
            macro_map: HashMap::new(),
            notes: Vec::new(),
            unit_x: 1.0,
            unit_y: 1.0,
            num_cells: 0,
            num_macros: 0,
            num_terminals: 0,
            row_height: 0.0,
            is_blockpacking: false,
            postscript_display: PostscriptDisplay::new(),
            layers: 1,
        };

        bc
    }

    pub fn add_box_deprecated(&self, pst: &mut PSTool, llx: f32, lly: f32, urx: f32, ury: f32) {
        let (scale, offset_x, offset_y) = pst.get_scale();
        pst.add_box(
            offset_x + llx * scale,
            offset_y + lly * scale,
            offset_x + urx * scale,
            offset_y + ury * scale,
        );
    }

    pub fn ps_terminals(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        // Terminals n the background
        pst.set_color(1.0, 0.3, 0.3, 1.0);
        for i in 0..self.cells.len() {
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            if self.cells[i].is_pad() {
                // pst.add_text(self.cellpos[i].x, self.cellpos[i].y, self.cells[i].name.clone());
                pst.add_box(
                    self.cellpos[i].x - 1.0,
                    self.cellpos[i].y - 1.0,
                    self.cellpos[i].x + self.cells[i].w + 1.0,
                    self.cellpos[i].y + self.cells[i].h + 1.0,
                );
            }
        }
    }
    pub fn ps_cellnames(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        // Terminals n the background
        pst.set_color(0.0, 0.0, 0.0, 1.0);
        for i in 0..self.cells.len() {
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            let x = self.cellpos[i].x + 0.4;
            let y = self.cellpos[i].y + 1.5;
            if !self.cells[i].is_pad() {
                if (display.cell_labels && !self.cells[i].is_macro())
                    || (display.macro_labels && self.cells[i].is_macro())
                {
                    pst.add_text(x, y, self.cells[i].name.clone());
                }
            }
        }
    }
    pub fn ps_display_pins(&self, i: usize, pst: &mut PSTool, display: &PostscriptDisplay) {
        pst.add_gsave();
        pst.set_color(1.0, 0.0, 0.0, 1.0);
        for pin in &self.cells[i].pins {
            let x = self.cellpos[i].x + pin.dx;
            let y = self.cellpos[i].y + pin.dy;
            pst.add_box(x - 0.5, y - 0.5, x + 1.0, y + 1.0);
        }
        pst.add_grestore();
    }
    pub fn ps_cells(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        pst.set_color(
            display.cell_color[0],
            display.cell_color[1],
            display.cell_color[2],
            1.0,
        );
        // pst.set_color(0.4, 0.4, 1.0, 1.0);
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() || self.cells[i].is_macro() {
                continue;
            }
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            pst.add_box(
                self.cellpos[i].x + 0.25,
                self.cellpos[i].y + 0.25,
                self.cellpos[i].x + self.cells[i].w - 0.5,
                self.cellpos[i].y + self.cells[i].h - 0.5,
            );
            if display.display_cell_pins {
                self.ps_display_pins(i, pst, display);
            }
        }
    }

    pub fn ps_macros(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        // Black outlines if we're coloring macro blocks
        pst.set_color(0.0, 0.0, 0.0, 1.0);
        pst.set_line_width(display.macro_line_weight);
        if !display.color_tag {
            pst.set_fill_color(
                display.macro_color[0],
                display.macro_color[1],
                display.macro_color[2],
                1.0,
            );
        }
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() || !self.cells[i].is_macro() {
                continue;
            }
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            if display.color_tag {
                let (r, g, b) = pstools::PSTool::gen_color(self.cells[i].tag as i32);
                pst.set_fill_color(r, g, b, 1.0);
            }

            pst.add_filled_box(
                self.cellpos[i].x + 0.25,
                self.cellpos[i].y + 0.25,
                self.cellpos[i].x + self.cells[i].w - 0.5,
                self.cellpos[i].y + self.cells[i].h - 0.5,
            );
            pst.add_box(
                self.cellpos[i].x + 0.25,
                self.cellpos[i].y + 0.25,
                self.cellpos[i].x + self.cells[i].w - 0.5,
                self.cellpos[i].y + self.cells[i].h - 0.5,
            );
            if display.display_macro_pins {
                self.ps_display_pins(i, pst, display);
            }
        }
    }

    pub fn ps_color(&self, pst: &mut pstools::PSTool, n: usize) {
        let (r, g, b) = PSTool::gen_color(n as i32);

        pst.set_color(r, g, b, 1.0);
    }
    /// Generate PostScript for the cell and macro positions, using
    /// the cell color group (or cell index if that does not exist).
    pub fn ps_color_cells(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        let (scale, offset_x, offset_y) = pst.get_scale();

        for i in 0..self.cells.len() {
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            let cn;
            if self.cell_color.is_some() {
                let color = self.cell_color.as_deref().unwrap();
                cn = color[i];
            } else {
                cn = i;
            }
            self.ps_color(pst, cn as usize);
            pst.add_box(
                self.cellpos[i].x + 0.25,
                self.cellpos[i].y + 0.25,
                self.cellpos[i].x + self.cells[i].w - 0.5,
                self.cellpos[i].y + self.cells[i].h - 0.5,
            );

            // pst.add_postscript(format!(
            //     "{:.1} {:.1} {:.1} {:.1} box",
            //     offset_x + scale * (self.cellpos[i].x + 0.25),
            //     offset_y + scale * (self.cellpos[i].y + 0.25),
            //     scale * (self.cells[i].w - 0.5),
            //     scale * (self.cells[i].h - 0.5)
            // ));
        }
    }
    pub fn ps_labels(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        pst.set_color(0.1, 0.1, 0.0, 1.0);
        pst.set_font(display.font_size, display.font.clone());
        for i in 0..self.cells.len() {
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            if !self.cells[i].is_pad() {
                if (self.cells[i].is_macro() && display.macro_labels)
                    || (!self.cells[i].is_macro() && display.cell_labels)
                {
                    pst.add_text(
                        self.cellpos[i].x + 1.0,
                        self.cellpos[i].y + 1.0,
                        self.cells[i].name.clone(),
                    );
                }
            }
        }
    }

    pub fn ps_display_net(&self, ni: usize, pst: &mut PSTool) {
        let net = &self.nets[ni];
        let mut cx = 0.0;
        let mut cy = 0.0;

        for pref in &net.pins {
            let (x, y) = self.pinloc(pref);
            cx += x;
            cy += y;
        }
        cx = cx / net.pins.len() as f32;
        cy = cy / net.pins.len() as f32;

        pst.add_gsave();
        pst.set_color(1.0, 0.0, 0.0, 1.0);
        for pref in &net.pins {
            let (x, y) = self.pinloc(pref);
            pst.add_line(x, y, cx, cy);
        }
        pst.set_color(0.1, 0.1, 0.1, 1.0);
        pst.add_text(cx, cy, format!("{}[{}] : {:6.1}", net.name, net.pins.len(), self.net_wl(net)));
        for pref in &net.pins {
            let (x, y) = self.pinloc(pref);
            pst.add_text(x, y, format!("{} : {}", self.cells[pref.parent_cell].name, pref.index));
        }
        pst.add_grestore();
    }

    pub fn ps_movement(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        if self.refpos.is_none() {
            return;
        }
        // Old cell positions
        let rp = self.refpos.as_deref().unwrap();
        pst.set_color(0.8, 0.8, 0.8, 1.0);
        for i in 0..self.cells.len() {
            let c = &self.cells[i];
            pst.add_box(
                rp[i].x + 0.5,
                rp[i].y + 0.5,
                rp[i].x + self.cells[i].w - 1.0,
                rp[i].y + self.cells[i].h - 1.0,
            );
        }

        pst.set_color(1.0, 0.0, 0.0, 1.0);

        for i in 0..self.cells.len() {
            if display.display_layer != None
                && self.cellpos[i].z as usize != display.display_layer.unwrap()
            {
                continue;
            }

            // let rp: Option<pstools::point::Point> = self.refpos.as_ref()[i];
            let c = &self.cells[i];
            let dx = c.w * 0.5;
            let dy = c.h * 0.5;
            pst.add_line(
                self.cellpos[i].x + dx,
                self.cellpos[i].y + dy,
                rp[i].x + dx,
                rp[i].y + dy,
            );
            let cx = self.cellpos[i].x + dx;
            let cy = self.cellpos[i].y + dy;
            pst.add_box(cx - 1.5, cy - 1.5, cx + 3.0, cy + 3.0);
        }
    }

    pub fn ps_stats(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        // Scale  the font
        let b = self.core();
        let height = 0.01 * b.dy(); // Font height is 1% of core height, should give 100 lines of text if needed
        pst.set_font(display.note_font_size, display.font.clone());
        pst.set_text_ln(height, b.dy() - height);
        pst.set_color(0.0, 0.0, 0.0, 1.0);
        for n in &self.notes {
            pst.add_text_ln(n.clone());
        }
        pst.add_text_ln(format!("HPWL: {}", self.wl()));
        pst.add_text_ln(format!(
            "{} cells, {} nets, {} rows",
            self.cells.len(),
            self.nets.len(),
            self.rows.len()
        ));
        pst.add_text_ln(format!("Row height: {}", self.row_height));
        let avg_len = self.wl() / self.nets.len() as f32;
        pst.add_text_ln(format!(
            "Average net length: {:.2}, {:.2} in row heights",
            avg_len,
            avg_len / self.row_height
        ));
    }

    /// Generates a PostScript file using the display parameters
    /// assigned to the bookshelf circuit structure.  Creates a
    /// PST writer, writes the file, and closes it.  To generate
    /// multiple PostScript images, all in the same file, use the
    /// postscript_display function.
    pub fn postscript(&self, filename: String) {
        // let mut pst = pstools::PSTool::new();
        // pst.add_postscript("/box {/h 2 1 roll def /w 2 1 roll def /oy 2 1 roll def /ox 2 1 roll def newpath ox oy moveto".to_string());
        // pst.add_postscript("ox w add oy lineto".to_string());
        // pst.add_postscript("ox w add oy h add lineto".to_string());
        // pst.add_postscript("ox oy h add lineto".to_string());
        // pst.add_postscript("closepath stroke} def".to_string());
        // let mut pst = self.postscript_prep();
        // let display = PostscriptDisplay::new();
        let mut pst = pstools::PSTool::new();
        self.postscript_display(&mut pst, &self.postscript_display);

        // self.ps_cells(&mut pst, &display);
        // self.ps_terminals(&mut pst, &display);
        // self.ps_cellnames(&mut pst, &display);
        // self.ps_stats(&mut pst, &display);

        // pst.set_border(40.0);
        pst.generate(filename).unwrap();
    }

    pub fn postscript_display_layer(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        // Save the notes in the comments
        let version = option_env!("BOOKSHELFGIT_HASH").unwrap_or(&"no hash");
        pst.add_comment(format!("Bookshelf git rev: {}", version));

        for n in &self.notes {
            pst.add_comment(n.clone());
        }
        pst.set_border(display.border);
        pst.set_font(display.font_size, display.font.clone());
        if display.underlay {
            let bounds = self.bounds();
            pst.set_fill_color(
                display.underlay_color[0],
                display.underlay_color[1],
                display.underlay_color[2],
                1.0,
            );
            pst.add_filled_box(bounds.llx, bounds.lly, bounds.urx, bounds.ury);
        }

        if display.display_macros {
            self.ps_macros(pst, display);
        }

        if display.display_cells {
            self.ps_cells(pst, display);
        }

        if display.macro_labels || display.cell_labels {
            self.ps_labels(pst, display);
        }

        if display.display_nets.is_some() {
            let dn = display.display_nets.as_ref().unwrap();
            for netname in dn {
                // println!("Display net {}", netname);
                let n_idx = self.net_index(netname);
                if n_idx.is_some() {
                    println!("Found net {netname} at index {}", n_idx.unwrap());
                    for p in &self.nets[n_idx.unwrap()].pins {
                        let cidx = p.parent_cell;
                        let pidx = p.index;
                        let c = &self.cells[cidx];
                        let pin = &c.pins[pidx];

                        // println!("  Cell {} at {} {}, pin offset {} {}", c.name, self.cellpos[cidx].x, self.cellpos[cidx].y, pin.dx, pin.dy);

                    }
                    self.ps_display_net(n_idx.unwrap(), pst);
                } else {
                    println!("Net {netname} not found");
                }
            }
        }

        // if display.color_cells {
        //     self.ps_color_cells(pst, display);
        // }
        if display.movement {
            self.ps_movement(pst, display);
        }
        if display.terminals {
            self.ps_terminals(pst, display);
        }
        // self.ps_cellnames(pst, &display);
        if display.boundingbox {
            self.ps_box(pst);
        }
        if display.notes {
            self.ps_stats(pst, display);
        }
    }

    pub fn postscript_display(&self, pst: &mut PSTool, display: &PostscriptDisplay) {
        if self.layers != 1 {
            let display_size = self.bounds();
            let mut disp = display.clone();
            for i in 0..self.layers {
                pst.add_comment(format!("Generating layer {i}"));
                println!("Display layer {i}");
                disp.display_layer = Some(i);
                self.postscript_display_layer(pst, &disp);
                pst.add_comment(format!("Translate {} {}", display_size.dx(), 0.0));
                pst.add_translate(display_size.dx() * 1.05, 0.0);
            }
        } else {
            self.postscript_display_layer(pst, display);
        }
    }

    pub fn postscript_wl(&self, filename: String) {
        let mut impact: Vec<f32> = vec![0.0 as f32; self.cells.len()];
        for c in 0..self.cells.len() {
            for p in &self.cells[c].pins {
                impact[c] += self.net_wl(&self.nets[p.parent_net]);
            }
        }
        let wl = self.wl();
        for c in 0..self.cells.len() {
            impact[c] = (impact[c] / wl) / self.cells[c].area();
        }
        let mut max = impact[0];
        let mut min = impact[0];
        for c in 0..self.cells.len() {
            max = max.max(impact[c]);
            min = min.min(impact[c]);
        }

        let range = max - min;
        println!("WL contribution range {} to {}", max, min);

        let mut pst = pstools::PSTool::new();
        pst.set_fill(true);
        for c in 0..self.cells.len() {
            let color = (impact[c] - min) / range;
            pst.set_color(color, 0.0, 1.0 - color, 1.0);
            pst.add_box(
                self.cellpos[c].x,
                self.cellpos[c].y,
                self.cellpos[c].x + self.cells[c].w,
                self.cellpos[c].y + self.cells[c].h,
            );
        }

        pst.set_border(40.0);
        pst.generate(filename).unwrap();
    }

    /// Returns statistics about the current design.  The
    /// * Number of macro blocks
    /// * Number of standard cells
    /// * Number of terminals
    /// * HWPL
    /// * Total area of logic elements (macros, cells)
    /// * macro area
    /// * cell area
    /// * Total area of rows
    /// * Utilization versus rows
    /// * Bounding box of logic elements
    /// * Utilization versus logic element bounding box
    /// * Deadspace of element bounding box (1.0 - above)
    ///
    /// let (num_macro, num_cell, num_terminal, hpwl, total_area, macro_area, cell_area, row_area, util_row, bbox, util_box, deadspace) = bc.statistics();
    pub fn statistics(
        &self,
        print: bool,
    ) -> (
        usize,
        usize,
        usize,
        f32,
        f32,
        f32,
        f32,
        f32,
        f32,
        BBox,
        f32,
        f32,
    ) {
        let mut num_terminal = 0;
        let mut num_macro = 0;
        let mut num_cell = 0;
        let mut total_area = 0.0;
        let mut macro_area = 0.0;
        let mut cell_area = 0.0;
        let mut row_area = 0.0;

        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() {
                num_terminal += 1;
            } else {
                if self.cells[i].is_macro() {
                    num_macro += 1;
                    macro_area += self.cells[i].area();
                } else {
                    num_cell += 1;
                    cell_area += self.cells[i].area();
                }
            }
        }
        for i in 0..self.rows.len() {
            row_area += self.rows[i].bounds.area();
        }
        total_area = cell_area + macro_area;

        let util_row = total_area / row_area;
        let bbox = self.circuit_bounds();
        let util_box = total_area / bbox.area();
        let deadspace = 1.0 - util_box;
        let hpwl = self.wl();

        if print {
            println!("Number of macros:    {num_macro}");
            println!("Number of cells:     {num_cell}");
            println!("Number of terminals: {num_terminal}");
            println!("HPWL:                {hpwl}");
            println!("Area of circuit:     {total_area}");
            println!("Area of macros:      {macro_area}");
            println!("Area of cells:       {cell_area}");
            println!("Row area:            {row_area}");
            println!("Row utilization:     {util_row}");
            println!("Bounding box of ckt: {bbox}");
            println!("BBox utilization:    {util_box}");
            println!("Deadspace:           {deadspace}");
        }

        (
            num_macro,
            num_cell,
            num_terminal,
            hpwl,
            total_area,
            macro_area,
            cell_area,
            row_area,
            util_row,
            bbox,
            util_box,
            deadspace,
        )
    }

    /// postscript_prep is deprecated - the definitions and functions
    /// that were previously generated are now part of the PSTool
    /// crate
    pub fn postscript_prep(&self) -> PSTool {
        let mut pst = pstools::PSTool::new();
        // pst.add_postscript("/box {/h 2 1 roll def /w 2 1 roll def /oy 2 1 roll def /ox 2 1 roll def newpath ox oy moveto".to_string());
        // pst.add_postscript("ox w add oy lineto".to_string());
        // pst.add_postscript("ox w add oy h add lineto".to_string());
        // pst.add_postscript("ox oy h add lineto".to_string());
        // pst.add_postscript("closepath stroke} def".to_string());

        // Outside boundary of the entire placed stuff...  With a little bit of deadband to make
        // sure we don't overlap a line.
        pst.set_color(0.0, 1.0, 0.0, 1.0);

        pst
    }

    pub fn ps_box(&self, pst: &mut PSTool) {
        let bb = self.bounds();
        pst.set_color(0.0, 1.0, 0.0, 1.0);

        pst.add_box(bb.llx - 3.0, bb.lly - 3.0, bb.urx + 6.0, bb.ury + 6.0);
        // Use generic PST box for the core area -- cells are using the macro, and
        // don't alter the core bounding box.
        pst.set_color(0.0, 0.0, 0.0, 1.0);
        let bb = self.core();
        pst.add_box(bb.llx, bb.lly, bb.urx, bb.ury);
    }

    pub fn bookshelf_display(&self) -> PostscriptDisplay {
        // Display { cells: true, terminals: true, notes: true, color_cells: false, labels: false, movement: false, boundingbox: true, rows: false}
        PostscriptDisplay::new()
    }
    pub fn cellweights(&self, cells: &Vec<usize>) -> f32 {
        let mut total = 0.0;
        for cell_id in cells {
            total = total + self.cells[*cell_id].area();
        }
        total
    }

    // Set the cell position -- the point is the center, we adjust for lower left
    pub fn set_cell_center(&mut self, cid: usize, loc: &Point) {
        self.cellpos[cid].x = loc.x - self.cells[cid].w / 2.0;
        self.cellpos[cid].y = loc.y - self.cells[cid].h / 2.0;
    }

    pub fn set_cell_centers(&mut self, cells: &Vec<usize>, loc: &Point) {
        for cid in cells {
            self.set_cell_center(*cid, loc);
        }
    }

    pub fn read_aux(filename: &String) -> BookshelfCircuit {
        let f = File::open(filename.clone()).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);
        let line = BookshelfCircuit::getline(&mut reader).unwrap();

        if LDBG {
            println!("Returned line {}", line);
        }

        let (nodef, netf, _wtf, plf, sclf) = scan_fmt!(
            &line,
            "RowBasedPlacement : {} {} {} {} {}",
            String,
            String,
            String,
            String,
            String
        )
        .unwrap();

        println!("Node file {}", nodef);

        let path = Path::new(&filename);

        let mut bc = BookshelfCircuit::new();

        bc.read_nodes(path.with_file_name(nodef).as_path());
        bc.read_nets(path.with_file_name(netf).as_path());
        bc.read_pl(path.with_file_name(plf).as_path(), false);
        bc.read_scl(path.with_file_name(sclf).as_path());
        if bc.rows.len() > 0 {
            bc.unit_x = bc.rows[0].site_spacing;
            bc.unit_y = bc.rows[0].bounds.dy();
            bc.row_height = bc.unit_y;
        }
        // Now go through and classify all the cell types
        bc.num_cells = 0;
        bc.num_macros = 0;
        bc.num_terminals = 0;
        for c in &mut bc.cells {
            if c.is_pad() {
                bc.num_terminals += 1;
            } else {
                if c.h > bc.row_height {
                    bc.num_macros += 1;
                    c.celltype = Celltype::Macro;
                } else {
                    bc.num_cells += 1;
                    c.celltype = Celltype::Cell;
                }
            }
        }

        println!(
            "Circuit read: {} cells, {} are terminals, {} are macros",
            bc.num_cells, bc.num_terminals, bc.num_macros
        );
        println!("Row height: {}", bc.row_height);

        if LDBG {
            println!("BC counter is {}", bc.counter);
        }

        bc
    }

    pub fn read_nodes(&mut self, filepath: &Path) -> usize {
        println!("Opening {}", filepath.to_string_lossy());

        let f = File::open(filepath).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);

        let _line = BookshelfCircuit::getline(&mut reader).unwrap();
        // println!("First line of nodes file {}", line);

        self.counter = self.counter + 1;

        // Look for the nodes line
        let mut num_node = 0 as i32;
        let mut num_term = 0 as i32;

        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if let Ok((nn)) = scan_fmt!(&line, "NumNodes : {d}", i32) {
            if LDBG {
                println!("Scan fmt worked, value is {}", nn);
            }
            num_node = nn;
        }

        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if let Ok((nt)) = scan_fmt!(&line, "NumTerminals : {d}", i32) {
            if LDBG {
                println!("Scan fmt worked, value is {}", nt);
            }
            num_term = nt;
        }

        println!("Nodes file has {} nodes, {} terminals", num_node, num_term);

        self.cells = Vec::with_capacity(num_node as usize);

        for i in 0..num_node {
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            // println!(" > line < {}", line);
            if let Ok((cellname, x, y)) = scan_fmt!(&line, " {} {} {}", String, String, String) {
                // println!(" Scanned cell {}  --> {} size {}x{}", i, cellname, x, y);
                let xf: f32 = x.parse().unwrap();
                let yf: f32 = y.parse().unwrap();
                // println!("  Floating point dimensions: {} {}", xf, yf);

                let mut isterminal = false;
                if line.contains("terminal") {
                    // println!("  -- TERMINAL");
                    isterminal = true;
                }

                let cn = self.find_cell(cellname.clone());
                // println!("Map cell to ID {}", cn);

                let c = Cell {
                    name: cellname,
                    w: xf,
                    h: yf,
                    original_w: xf,
                    original_h: yf,
                    min_aspect: 0.0,
                    max_aspect: 0.0,
                    // x: 0.0,
                    // y: 0.0,
                    pins: Vec::new(),
                    // terminal: isterminal,
                    celltype: Celltype::Cell,
                    soft: None,
                    fixed_location: None,
                    // is_macro: false,
                    //is_soft: false,
                    can_rotate: false,
                    tag: 0,
                    contents: Vec::new(),
                    ..Default::default()
                };

                self.cells.push(c);

                let cp = Point {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    // orientation: 0,
                };
                self.cellpos.push(cp);

                let co = Orientation::N;
                self.orient.push(co);
            } else {
                println!("Not ok match");
            }
        }

        0
    }
    pub fn write_wts(&self, filepath: &String) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA wts 1.0").unwrap();
    }
    pub fn write_nodes(&self, filepath: &String) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA nodes 1.0").unwrap();
        writeln!(&mut f, "# Generated by bookshelf_r").unwrap();
        let mut num_fixed = 0;
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() {
                num_fixed += 1;
            }
        }
        writeln!(&mut f, "NumNodes : {}", self.cells.len()).unwrap();
        writeln!(&mut f, "NumTerminals : {}", num_fixed).unwrap();
        for c in &self.cells {
            if c.is_pad() {
                writeln!(&mut f, "{}  {} {} terminal", c.name, c.w, c.h).unwrap();
            } else {
                writeln!(&mut f, "{}  {} {}", c.name, c.w, c.h).unwrap();
            }
        }
    }

    pub fn write_nodes_fixed(&mut self, filepath: &String) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA nodes 1.0").unwrap();
        writeln!(&mut f, "# Generated by bookshelf_r").unwrap();
        let mut num_fixed = 0;
        for i in 0..self.cells.len() {
            if self.cells[i].is_macro() || self.cells[i].is_pad() {
                num_fixed += 1;
            }
        }
        writeln!(&mut f, "NumNodes : {}", self.cells.len()).unwrap();
        writeln!(&mut f, "NumTerminals : {}", num_fixed).unwrap();
        for c in &self.cells {
            if c.is_macro() || c.is_pad() {
                writeln!(&mut f, "{}  {} {} terminal", c.name, c.w, c.h).unwrap();
            } else {
                writeln!(&mut f, "{}  {} {}", c.name, c.w, c.h).unwrap();
            }
        }
    }

    pub fn write_nets_center(&self, filepath: &String) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA nets 1.0").unwrap();
        writeln!(&mut f, "# Pin Centering from bookshelf_r").unwrap();
        writeln!(&mut f, "NumNets : {}", self.nets.len()).unwrap();
        let mut num_pins = 0;
        for net in &self.nets {
            num_pins += net.pins.len();
        }
        writeln!(&mut f, "NumPins : {}", num_pins).unwrap();
        for net in &self.nets {
            writeln!(&mut f, "NetDegree : {} {}", net.pins.len(), net.name).unwrap();
            for p in &net.pins {
                let c = &self.cells[p.parent_cell];
                // When we read a net in, the location is assumed to be relative to
                // the center of the cell.  For the bookshelf reader, we add
                // half cell width and height, so everything is relative to the
                // lower left corner
                writeln!(&mut f, " {} B : 0 0", c.name).unwrap();
            }
        }
    }

    pub fn write_nets_trunc(&self, filepath: &String) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA nets 1.0").unwrap();
        writeln!(&mut f, "# Pin location truncation from bookshelf_r").unwrap();
        writeln!(&mut f, "NumNets : {}", self.nets.len()).unwrap();
        let mut num_pins = 0;
        for net in &self.nets {
            num_pins += net.pins.len();
        }
        writeln!(&mut f, "NumPins : {}", num_pins).unwrap();
        for net in &self.nets {
            writeln!(&mut f, "NetDegree : {} {}", net.pins.len(), net.name);
            for p in &net.pins {
                let c = &self.cells[p.parent_cell];
                let pin = &c.pins[p.index];
                // For truncation, the internal XY locations of the pin have been adjusted to
                // be relative to lower left corner.  Have to subtract off half cell width and
                // height to get the correct location in the NETS file.
                writeln!(
                    &mut f,
                    " {} B : {:.1} {:.1}",
                    c.name,
                    pin.dx - c.w / 2.0,
                    pin.dy - c.h / 2.0
                )
                .unwrap();
            }
        }
    }

    pub fn read_nets(&mut self, filepath: &Path) -> usize {
        // println!("Opening {}", filename);

        let f = File::open(filepath).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);

        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if LDBG {
            println!("First line of nets file {}", line);
        }

        self.counter = self.counter + 1;

        // Look for the nodes line
        let mut num_nets = 0 as usize;
        let mut num_pins = 0 as usize;

        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if let Ok((nn)) = scan_fmt!(&line, "NumNets : {d}", usize) {
            if LDBG {
                println!("Scan fmt worked, value is {}", nn);
            }
            num_nets = nn;
        }

        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if let Ok(np) = scan_fmt!(&line, "NumPins : {d}", usize) {
            if LDBG {
                println!("Scan fmt worked, value is {}", np);
            }
            num_pins = np;
        }

        if LDBG {
            println!("Nets file has {} nets, {} pins", num_nets, num_pins);
        }
        self.nets = Vec::with_capacity(num_nets);

        for nidx in 0..num_nets {
            let line1 = BookshelfCircuit::getline(&mut reader).unwrap();
            // Hack the line format -- block packing examples don't have net names?
            let line = format!("{} net{}", line1, nidx);

            if let Ok((nd, nn)) = scan_fmt!(&line, "NetDegree : {d} {}", usize, String) {
                if LDBG {
                    println!("Net {} degree {}", nn, nd);
                }
                let netnum = self.find_net(nn.clone());
                let mut net = Net {
                    name: nn.clone(),
                    pins: Vec::with_capacity(nd),
                    weight: 1.0,
                    fixed: BBox::new(),
                };

                for p in 0..nd {
                    let mut cellname: String = "".to_string();
                    let mut dx: f32 = 0.0;
                    let mut dy: f32 = 0.0;

                    let line = BookshelfCircuit::getline(&mut reader).unwrap();
                    if LDBG {
                        println!("Pin line {}", line);
                    }

                    if let Ok((cn, sdir, colon, sdx, sdy)) = scan_fmt!(
                        &line,
                        " {} {} {} {} {}",
                        String,
                        String,
                        String,
                        String,
                        String
                    ) {
                        cellname = cn.clone();
                        if LDBG {
                            println!("PIN NAME {} sdx {} sdy {}", cellname, sdx, sdy);
                        }

                        dx = sdx.parse().unwrap();
                        dy = sdy.parse().unwrap();
                    } else if let Ok((cn, sdir)) = scan_fmt!(&line, " {} {}", String, String) {
                        cellname = cn.clone();
                    }

                    if LDBG {
                        println!("Create pin for cell {} at {} {}", cellname, dx, dy);
                    }
                    let cidx = self.find_cell(cellname);

                    let pr = PinRef {
                        parent_cell: cidx,
                        index: self.cells[cidx].pins.len(),
                    };
                    // Move pin offsets so that they are relative to the
                    // lower left corner of a cell.  When cell orientations
                    // are changed, need to take this into account.
                    let offx = self.cells[cidx].w / 2.0;
                    let offy = self.cells[cidx].h / 2.0;

                    net.pins.push(pr);
                    let pi = PinInstance {
                        name: "".to_string(),
                        dx: dx + offx,
                        dy: dy + offy,
                        parent_cell: cidx,
                        parent_net: nidx,
                        details: vec![PinDetail { dx: dx, dy: dy }],
                    };

                    self.cells[cidx].pins.push(pi);
                }
                self.nets.push(net);
            }
        }

        0
    }

    pub fn read_pl(&mut self, filepath: &Path, reference: bool) -> usize {
        // println!("Opening {}", filename);

        let f = File::open(filepath).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);

        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if LDBG {
            println!("First line of PL file {}", line);
        }

        let mut refpos = Vec::new();
        if reference {
            refpos = self.cellpos.clone();
        }

        loop {
            let line = BookshelfCircuit::getline(&mut reader);
            match line {
                Ok(l) => {
                    if LDBG {
                        println!("Read PL line {}", l);
                    }
                    if let Ok((cellname, x, y)) = scan_fmt!(&l, " {} {} {}", String, String, String)
                    {
                        let cidx = self.find_cell(cellname.clone());
                        if !reference {
                            self.cellpos[cidx].x = x.parse().unwrap();
                            self.cellpos[cidx].y = y.parse().unwrap();
                            if LDBG {
                                println!(
                                    "  Locate cell {} idx {} at {} {}",
                                    cellname, cidx, self.cellpos[cidx].x, self.cellpos[cidx].y
                                );
                            }
                        } else {
                            refpos[cidx].x = x.parse().unwrap();
                            refpos[cidx].y = y.parse().unwrap();
                        }
                        self.orient[cidx] = Orientation::N;
                        // Try to get the orientation
                        if let Ok((_cellname, _x, _y, orient)) =
                            scan_fmt!(&l, " {} {} {} : {}", String, String, String, String)
                        {
                            // println!("Got orientation {} for cell {}", orient, cellname);
                            self.set_orientation(cidx, Orientation::from_string(&orient));
                        }
                    }
                }
                Err(_e) => {
                    if reference {
                        self.refpos = Some(refpos);
                    }
                    // End of file
                    return 0;
                }
            }
        }

        0
    }

    pub fn read_plx(&mut self, filepath: &String) -> usize {
        let mut lineio = match LineIO::new(filepath) {
            Ok(reader) => reader,
            Err(error) => {
                panic! {"Failed to open a file {error}"};
            }
        };

        loop {
            let s = match lineio.getline() {
                Ok(str) => str,
                Err(_error) => break,
            };
            // println!("PLX {s}");
            let parsed = sscanf::sscanf!(s, "{str} {f32} {f32} {f32} {f32} {f32} {f32} : {str}");
            if parsed.is_ok() {
                let (name, x, y, z, w, h, dz, orient) = parsed.unwrap();
                // println!("PLX {} at {} {}", name, x, y);
                let n = name.trim().to_string();
                let idx = self.cell_index(&n);
                if idx.is_some() {
                    // println!("FOUND Cell {} is index {}", n, idx.unwrap());
                    let ci = idx.unwrap();
                    self.cellpos[ci].x = x;
                    self.cellpos[ci].y = y;
                    self.cellpos[ci].z = z;
                    self.cells[ci].w = w;
                    self.cells[ci].h = h;
                    self.centerpin(ci);
                } else {
                    println!("PLX error: cell {} not found", n);
                }
            }
        }

        0
    }

    /// Sets the refpos values to be the current locations.  Prior to making a
    /// significant change to locations (legalization, for example), it may
    /// be useful to make a snapshot of original locations, so that the
    /// movement can be visualized.
    pub fn set_refpos(&mut self) {
        self.refpos = Some(self.cellpos.clone());
    }

    pub fn write_pl(&self, filepath: String, annotate: &Vec<String>) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA pl 1.0").unwrap();

        writeln!(&mut f, "# Generated by bookshelf_r.  HPWL {}", self.wl()).unwrap();
        writeln!(&mut f, "# Core   {}", self.core()).unwrap();
        let cell_bb = self.cell_bounds();
        writeln!(&mut f, "# Bounds {}", cell_bb).unwrap();
        writeln!(
            &mut f,
            "# Movable area : {}, utilization {}",
            self.cell_area(),
            self.cell_area() / cell_bb.area()
        )
        .unwrap();
        for s in annotate {
            writeln!(&mut f, "# {}", s).unwrap();
        }
        for i in 0..self.cells.len() {
            let c = &self.cells[i];
            if !c.is_pad() {
                writeln!(
                    &mut f,
                    "{}  {} {} : {}",
                    c.name, self.cellpos[i].x, self.cellpos[i].y, self.orient[i]
                )
                .unwrap();
            } else {
                writeln!(
                    &mut f,
                    "{}  {} {} : {} /FIXED",
                    c.name, self.cellpos[i].x, self.cellpos[i].y, self.orient[i]
                )
                .unwrap();
            }
        }
    }

    pub fn write_plx(&self, filepath: &String, annotate: &Vec<String>) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "Binghamton plx 1.0").unwrap();

        writeln!(&mut f, "# Generated by bookshelf_r.  HPWL {}", self.wl()).unwrap();
        writeln!(&mut f, "# Core   {}", self.core()).unwrap();
        let cell_bb = self.cell_bounds();
        writeln!(&mut f, "# Bounds {}", cell_bb).unwrap();
        writeln!(
            &mut f,
            "# Movable area : {}, utilization {}",
            self.cell_area(),
            self.cell_area() / cell_bb.area()
        )
        .unwrap();
        for s in annotate {
            writeln!(&mut f, "# {}", s).unwrap();
        }
        for i in 0..self.cells.len() {
            let c = &self.cells[i];
            if !c.is_pad() {
                writeln!(
                    &mut f,
                    "{}  {} {} {} {} {} {} : {}",
                    c.name,
                    self.cellpos[i].x,
                    self.cellpos[i].y,
                    self.cellpos[i].z,
                    c.w,
                    c.h,
                    1.0,
                    self.orient[i]
                )
                .unwrap();
            } else {
                writeln!(
                    &mut f,
                    "{}  {} {} {} {} {} {} : {} /FIXED",
                    c.name,
                    self.cellpos[i].x,
                    self.cellpos[i].y,
                    0.0,
                    c.w,
                    c.h,
                    1.0,
                    self.orient[i]
                )
                .unwrap();
            }
        }
    }

    /// Writes a PL formatted placement fil, marking all macro blocks as
    /// fixed.  Useful for setting fixed locations on macro blocks, so that
    /// the placement can be post-processed by an analytic placer.
    pub fn write_pl_fix(&self, filepath: String, annotate: &Vec<String>) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA pl 1.0").unwrap();
        writeln!(&mut f, "# Generated by bookshelf_r.  HPWL {}", self.wl()).unwrap();
        for s in annotate {
            writeln!(&mut f, "# {}", s).unwrap();
        }
        for i in 0..self.cells.len() {
            let c = &self.cells[i];
            if c.is_macro() || c.is_pad() {
                writeln!(
                    &mut f,
                    "{}  {} {} : {} /FIXED",
                    c.name, self.cellpos[i].x, self.cellpos[i].y, self.orient[i]
                )
                .unwrap();
            } else {
                writeln!(
                    &mut f,
                    "{}  {} {} : {}",
                    c.name, self.cellpos[i].x, self.cellpos[i].y, self.orient[i]
                )
                .unwrap();
            }
        }
    }

    pub fn write_pl_clean(&self, filepath: &Path, annotate: &Vec<String>) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA pl 1.0").unwrap();
        writeln!(&mut f, "# Generated by bookshelf_r.  HPWL {}", self.wl()).unwrap();
        for s in annotate {
            writeln!(&mut f, "# {}", s).unwrap();
        }
        for i in 0..self.cells.len() {
            let c = &self.cells[i];

            if c.is_pad() {
                writeln!(
                    &mut f,
                    "{}  {} {} : {} /FIXED",
                    c.name, self.cellpos[i].x, self.cellpos[i].y, self.orient[i],
                )
                .unwrap();
            } else {
                writeln!(
                    &mut f,
                    "{}  {} {} : N",
                    c.name, self.cellpos[i].x, self.cellpos[i].y
                )
                .unwrap();
            }
        }
    }

    pub fn read_scl(&mut self, filepath: &Path) -> usize {
        let f = File::open(filepath).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);
        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if LDBG {
            println!("First line of SCL file {}", line);
        }

        let mut num_rows = 0;
        let line = BookshelfCircuit::getline(&mut reader).unwrap();
        if let Ok(nr) = scan_fmt!(&line.to_lowercase(), "numrows : {d}", usize) {
            println!("SCL has {} rows", nr);
            num_rows = nr;
        } else {
            println!("Error on rows line {}", line)
        }

        for row in 0..num_rows {
            if LDBG {
                println!("Row {}", row);
            }
            // CoreRow Horizontal
            let line = BookshelfCircuit::getline(&mut reader).unwrap();

            let mut coordinate = 0 as f32;
            let mut height = 0 as f32;
            let mut sitewidth = 0 as f32;
            let mut sitespacing = 0 as f32;
            let mut orient = 0 as u32;
            let mut symmetry = 0 as u32;
            let mut origin = 0 as f32;
            let mut numsites = 0 as f32;

            // Coordinate : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok(crd) = scan_fmt!(&line, " Coordinate : {d}", f32) {
                if LDBG {
                    println!("  Coord {}", crd);
                }
                coordinate = crd;
            }
            // Height : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok(ht) = scan_fmt!(&line, " Height : {d}", f32) {
                if LDBG {
                    println!("  Height {}", ht);
                }
                height = ht;
            }
            // Sitewidth : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok(sw) = scan_fmt!(&line, " Sitewidth : {d}", f32) {
                if LDBG {
                    println!("  Sitewidth {}", sw);
                }
                sitewidth = sw;
            }
            // Sitespacing : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok(ss) = scan_fmt!(&line, " Sitespacing : {d}", f32) {
                if LDBG {
                    println!("  Spacing {}", ss);
                }
                sitespacing = ss;
            }
            // Siteorient : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok(so) = scan_fmt!(&line, " Siteorient : {s}", String) {
                if LDBG {
                    println!("  Orient {}", so);
                }
                orient = 0;
            }
            // Sitesymmetry : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok(sym) = scan_fmt!(&line, " Sitesymmetry : {s}", String) {
                if LDBG {
                    println!("  Symmetry {}", sym);
                }
                symmetry = 0;
            }
            // SubrowOrigin : n  Numsites : n
            let line = BookshelfCircuit::getline(&mut reader).unwrap();
            if let Ok((sro, ns)) = scan_fmt!(
                &line.to_lowercase(),
                " subroworigin : {d} numsites : {d}",
                f32,
                f32
            ) {
                if LDBG {
                    println!("  SRO  {}  NS {}", sro, ns);
                }
                origin = sro;
                numsites = ns;
            }

            // End line
            let _line = BookshelfCircuit::getline(&mut reader).unwrap();
            let mut bounds = BBox::new();
            bounds.addpoint(origin, coordinate);
            bounds.addpoint(origin + numsites * sitewidth, coordinate + height);
            self.rows.push(Row {
                name: "row".to_string(),
                bounds: bounds,
                site_spacing: sitespacing,
            });
        }

        0
    }

    pub fn write_scl(&self, filepath: &String) {
        let mut f = File::create(filepath).unwrap();
        writeln!(&mut f, "UCLA scl 1.0").unwrap();
        writeln!(&mut f, "# Generated by bookshelf_r\n").unwrap();
        writeln!(&mut f, "Numrows : {}\n", self.rows.len());
        for r in &self.rows {
            writeln!(&mut f, "CoreRow Horizontal").unwrap();
            writeln!(&mut f, " Coordinate   : {}", r.bounds.lly).unwrap();
            writeln!(&mut f, " Height       : {}", r.bounds.dy()).unwrap();
            writeln!(&mut f, " Sitewidth    : {}", 1).unwrap();
            writeln!(&mut f, " Sitespacing   : {}", r.site_spacing).unwrap();
            writeln!(&mut f, " Siteorient   : N").unwrap();
            writeln!(&mut f, " Sitesymmetry : Y").unwrap();
            writeln!(
                &mut f,
                " SubrowOrigin : {} Numsites : {}",
                r.bounds.llx,
                r.bounds.dx()
            )
            .unwrap();
            writeln!(&mut f, "End").unwrap();
        }
    }

    pub fn write_aux(&self, base: &String) {
        let mut f = File::create(format!("{}.aux", base)).unwrap();
        // writeln!(&mut f, "UCLA aux 1.0").unwrap();
        writeln!(
            &mut f,
            "RowBasedPlacement : {base}.nodes {base}.nets {base}.wts {base}.pl {base}.scl"
        )
        .unwrap();
        writeln!(&mut f, "# Converted by write_aux from bookshelf_r").unwrap();
        for n in &self.notes {
            writeln!(&mut f, "# {}", n).unwrap();
        }

        self.write_nodes(&format!("{}.nodes", base));
        self.write_nets_center(&format!("{}.nets", base));
        self.write_wts(&format!("{}.wts", base));
        self.write_pl(format!("{}.pl", base), &self.notes);
        self.write_scl(&format!("{}.scl", base));
    }

    pub fn cell_area(&self) -> f32 {
        let mut tot_area = 0.0;
        for c in &self.cells {
            if c.is_pad() {
                // tot_pads = tot_pads + 1;
            } else {
                tot_area = tot_area + c.area();
            }
        }

        tot_area
    }
    pub fn cell_bounds(&self) -> BBox {
        let mut bb = BBox::new();
        for c in 0..self.cells.len() {
            if !self.cells[c].is_pad() {
                bb.addpoint(self.cellpos[c].x, self.cellpos[c].y);
                bb.addpoint(
                    self.cellpos[c].x + self.cells[c].w,
                    self.cellpos[c].y + self.cells[c].h,
                );
            }
        }
        bb
    }

    pub fn summarize(&self) {
        println!("---- CIRCUIT SUMMARY INFORMATION ----");
        println!(
            "Circuit has {} cells, {} nets, {} rows",
            self.cells.len(),
            self.nets.len(),
            self.rows.len()
        );
        let mut tot_pads = 0;
        let mut tot_area = 0.0;
        for c in &self.cells {
            if c.is_pad() {
                tot_pads = tot_pads + 1;
            } else {
                tot_area = tot_area + c.area();
            }
        }

        let mut tot_row_area = 0.0;
        for r in &self.rows {
            tot_row_area = tot_row_area + r.bounds.area();
        }
        let b = self.circuit_bounds();

        println!(
            "{} pads.\nTotal circuit area: {}\nTotal row area: {}\nBBox bounds {}\nRow Utilization: {}\nBBox Utilization {:8.6}",
            tot_pads,
            tot_area,
            tot_row_area,
            b,
            tot_area / tot_row_area,
            tot_area / b.area(),
        );
        println!("Wire length: {}", self.wl());
        println!(
            "Cells: {} Macros: {} Terminals {}",
            self.num_cells, self.num_macros, self.num_terminals
        );
        println!("---------------");
        // for i in self.cells.len() - 10..self.cells.len() {
        //     println!(
        //         "Cell {} size {} x {}",
        //         self.cells[i].name, self.cells[i].w, self.cells[i].h
        //     );
        //     for p in &self.cells[i].pins {
        //         println!(
        //             "  Pin at {} {} net {}",
        //             p.dx, p.dy, self.nets[p.parent_net].name
        //         );
        //     }
        // }
        // for rn in 0..6.min(self.rows.len()) {
        //     println!("Row {}  ({}, {}) to ({}, {})", rn,
        //     self.rows[rn].bounds.llx, self.rows[rn].bounds.lly, self.rows[rn].bounds.urx, self.rows[rn].bounds.ury);
        // }
    }

    fn getline(reader: &mut BufReader<File>) -> std::io::Result<String> {
        loop {
            let mut line = String::new();
            let _len = reader.read_line(&mut line).unwrap();
            // println!("Read in {} bytes, line {}", _len, line);

            if _len == 0 {
                return std::result::Result::Err(Error::new(ErrorKind::Other, "end of file"));
            }

            if line.starts_with("#") {
                // println!("Skip comment.");
                continue;
            }

            if _len == 1 {
                continue;
            }

            return Ok(line.trim().to_string());
        }
        // Error::new(ErrorKind::Other, "Not reachable FILE IO error");
    }

    fn getmatch(reader: &mut BufReader<File>, fmt: String) -> std::io::Result<String> {
        loop {
            let line = match BookshelfCircuit::getline(reader) {
                Ok(line) => {
                    println!("Try to match {} and {}", line, fmt);
                    return Ok(line);
                }
                Err(e) => {
                    return Err(e);
                }
            };
        }
        // std::result::Result::Err(Error::new(ErrorKind::Other, "No match"))
    }

    pub fn cell_index(&self, name: &String) -> Option<usize> {
        let entry = self.cell_map.get(name);
        match entry {
            Some(rv) => return Some(*rv),
            _ => return None,
        }
    }

    fn find_cell(&mut self, newstr: String) -> usize {
        let v = self.cell_map.len();
        let entry = self.cell_map.get(&newstr);
        match entry {
            Some(rv) => return *rv,
            None => self.cell_map.insert(newstr.clone(), v),
        };

        v
    }

    pub fn net_index(&self, name: &String) -> Option<usize> {
        let entry = self.net_map.get(name);
        match entry {
            Some(rv) => return Some(*rv),
            _ => return None,
        }
    }

    fn find_net(&mut self, newstr: String) -> usize {
        let v = self.net_map.len();
        let entry = self.net_map.get(&newstr);
        match entry {
            Some(rv) => return *rv,
            None => self.net_map.insert(newstr.clone(), v),
        };

        v
    }
    fn find_macro(&mut self, newstr: String) -> usize {
        let v = self.macro_map.len();
        let entry = self.macro_map.get(&newstr);
        match entry {
            Some(rv) => return *rv,
            None => self.macro_map.insert(newstr.clone(), v),
        };

        v
    }
    pub fn net_wl(&self, n: &Net) -> f32 {
        return self.net_wl_pos(n, &self.cellpos);

        // let mut first = true;
        // let mut llx = 0.0;
        // let mut lly = 0.0;
        // let mut urx = 0.0;
        // let mut ury = 0.0;
        // for pref in &n.pins {
        //     let px =
        //         self.cellpos[pref.parent_cell].x + self.cells[pref.parent_cell].pins[pref.index].dx;
        //     let py =
        //         self.cellpos[pref.parent_cell].y + self.cells[pref.parent_cell].pins[pref.index].dy;

        //     if first {
        //         llx = px;
        //         urx = px;
        //         lly = py;
        //         ury = py;
        //         first = false;
        //     } else {
        //         llx = llx.min(px);
        //         urx = urx.max(px);
        //         lly = lly.min(py);
        //         ury = ury.max(py);
        //     }
        // }
        // let len = (urx - llx) + (ury - lly);

        // len
    }

    /// For some tasks -- detail placement, for example -- it is useful
    /// to be able to calculate net wire lengths, given a set of locations
    /// for cells (and not the locations included with the BookshelfCircuit struct).
    /// The pos array should be as large as the number of cells in the circuit, and
    /// use the same indexing.
    pub fn net_wl_pos(&self, n: &Net, pos: &Vec<Point>) -> f32 {
        let mut first = true;
        let mut llx = 0.0;
        let mut lly = 0.0;
        let mut urx = 0.0;
        let mut ury = 0.0;
        for pref in &n.pins {
            let px = pos[pref.parent_cell].x + self.cells[pref.parent_cell].pins[pref.index].dx;
            let py = pos[pref.parent_cell].y + self.cells[pref.parent_cell].pins[pref.index].dy;

            if first {
                llx = px;
                urx = px;
                lly = py;
                ury = py;
                first = false;
            } else {
                llx = f32::min(llx, px); // llx.min(px as f32);
                urx = f32::max(urx, px); // urx.max(px as f32);
                lly = f32::min(llx, py); // lly.min(py as f32);
                ury = f32::max(ury, py); // ury.max(py as f32);
            }
        }
        let len = (urx - llx) + (ury - lly);

        len
    }

    pub fn wl(&self) -> f32 {
        let mut total = 0.0;
        let mut counter = 0;

        for n in &self.nets {
            if counter > 0 {
                println!("WL for net {}", n.name);
            }
            let mut first = true;
            let mut llx = 0.0;
            let mut lly = 0.0;
            let mut urx = 0.0;
            let mut ury = 0.0;
            for pref in &n.pins {
                let px = self.cellpos[pref.parent_cell].x
                    + self.cells[pref.parent_cell].pins[pref.index].dx;
                let py = self.cellpos[pref.parent_cell].y
                    + self.cells[pref.parent_cell].pins[pref.index].dy;
                if counter > 0 {
                    println!(
                        "Pinref cell {} pin {} at {} {}",
                        self.cells[pref.parent_cell].name, pref.index, px, py
                    );
                }
                if first {
                    llx = px;
                    urx = px;
                    lly = py;
                    ury = py;
                    first = false;
                } else {
                    llx = f32::min(llx, px); // llx.min(px as f32);
                    urx = f32::max(urx, px); // urx.max(px as f32);
                    lly = f32::min(lly, py); // lly.min(py as f32);
                    ury = f32::max(ury, py); // ury.max(py as f32);
                }
            }
            let len = (urx - llx) + (ury - lly);
            if counter > 0 {
                println!("BBox {} {}   {} {}   len {} ", llx, lly, urx, ury, len);
            }
            counter = counter - 1;
            total = total + len;
        }
        total as f32
    }

    /// Moves the pins in a cell (or macro) to the center (using the current width and height)
    pub fn centerpin(&mut self, cellid: usize) {
        let dx = self.cells[cellid].w * 0.5;
        let dy = self.cells[cellid].h * 0.5;

        for p in &mut self.cells[cellid].pins {
            p.dx = dx;
            p.dy = dy;
        }
    }

    /// Moves all pins for all cells (or macros) to the center.
    pub fn centerpins(&mut self) {
        for i in 0..self.cells.len() {
            if !self.cells[i].is_pad() {
                self.centerpin(i);
            }
        }
    }

    pub fn core(&self) -> BBox {
        let mut result = BBox::new();
        if self.rows.len() > 0 {
            for r in &self.rows {
                result.expand(&r.bounds);
            }
        } else {
            // If no rows are specified, we create a square core area.
            let area = self.cell_area();
            let side = area.sqrt() * 1.10;
            result.addpoint(0.0, 0.0);
            result.addpoint(side, side);
        }
        result
    }

    pub fn bounds(&self) -> BBox {
        let mut result = self.core(); // Get the bounds of the placement area
        for c in 0..self.cells.len() {
            let cp = &self.cellpos[c];
            let cell = &self.cells[c];
            result.addpoint(cp.x, cp.y);
            result.addpoint(cp.x + cell.w, cp.y + cell.h);
        }
        result
    }
    pub fn circuit_bounds(&self) -> BBox {
        let mut result = self.core(); // Get the bounds of the placement area
        for c in 0..self.cells.len() {
            if self.cells[c].is_pad() {
                continue;
            }
            let cp = &self.cellpos[c];
            let cell = &self.cells[c];
            result.addpoint(cp.x, cp.y);
            result.addpoint(cp.x + cell.w, cp.y + cell.h);
        }
        result
    }
    pub fn mincore(&self) -> BBox {
        let mut core = self.core();
        let mut total = 0.0;
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() == false {
                total = total + self.cells[i].area();
            }
        }
        let core_area = core.area();
        let utilization = total / core_area;
        let scale = utilization.sqrt();

        let dx = core.dx() * scale;
        let dy = core.dy() * scale;

        let offset_x = (core.dx() - dx) * 0.5;
        let offset_y = (core.dy() - dy) * 0.5;

        let mut mincore = core;
        mincore.llx = mincore.llx + offset_x;
        mincore.lly = mincore.lly + offset_y;
        mincore.urx = mincore.llx + dx;
        mincore.ury = mincore.lly + dy;

        println!("Minimum core: {} --> {}", core, mincore);

        mincore
    }
    pub fn leftcore(&self) -> BBox {
        let mut core = self.core();
        let mut total = 0.0;
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() == false {
                total = total + self.cells[i].area();
            }
        }
        let core_area = core.area();
        let utilization = total / core_area;

        let dx = core.dx() * utilization;
        let dy = core.dy();

        let offset_x = 0.0;
        let offset_y = 0.0;

        let mut leftcore = core;
        leftcore.llx = leftcore.llx + offset_x;
        leftcore.lly = leftcore.lly + offset_y;
        leftcore.urx = leftcore.llx + dx;
        leftcore.ury = leftcore.lly + dy;

        println!("Left-aligned core: {} --> {}", core, leftcore);

        leftcore
    }

    pub fn expand(&mut self) {
        let mut bb = BBox::new();
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() {
                continue;
            }
            bb.addpoint(self.cellpos[i].x, self.cellpos[i].y);
            bb.addpoint(
                self.cellpos[i].x + self.cells[i].w,
                self.cellpos[i].y + self.cells[i].w,
            );
        }
        let width = bb.dx();
        let offset = bb.llx - self.rows[0].bounds.llx;
        // Amount of excess space
        let space = self.rows[0].bounds.dx() - bb.dx();
        self.notes.push(format!("Expanded with space {}", space));
        self.notes
            .push(format!("Prior to expansion: {}", self.wl()));
        self.notes.push(format!("Original bounding box: {}", bb));
        self.notes.push(format!("Offset {}", offset));

        // Now go through and distribute the space
        bb = BBox::new();
        for i in 0..self.cells.len() {
            if self.cells[i].is_pad() {
                continue;
            }
            // How far along the original spacing line
            let x = (self.cellpos[i].x - offset) + self.cells[i].w;
            let ratio = x / width;
            let movement = (ratio * space).round();
            self.cellpos[i].x += movement - offset;
            bb.addpoint(self.cellpos[i].x, self.cellpos[i].y);
            bb.addpoint(
                self.cellpos[i].x + self.cells[i].w,
                self.cellpos[i].y + self.cells[i].w,
            );
        }
        self.notes.push(format!("After expansion: {}", self.wl()));
        self.notes.push(format!("Expanded bounding box: {}", bb));
    }
    pub fn pinloc(&self, pr: &PinRef) -> (f32, f32) {
        let px = self.cellpos[pr.parent_cell].x + self.cells[pr.parent_cell].pins[pr.index].dx;
        let py = self.cellpos[pr.parent_cell].y + self.cells[pr.parent_cell].pins[pr.index].dy;
        (px, py)
    }

    pub fn read_blockpacking(filename: String) -> BookshelfCircuit {
        let f = File::open(filename.clone()).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);
        let line = BookshelfCircuit::getline(&mut reader).unwrap();

        if LDBG {
            println!("Returned line {}", line);
        }

        let parsed = sscanf::sscanf!(line, "BlockPacking : {str} {str} {str}");
        let (blockf, netf, plf) = parsed.unwrap();

        println!("Block file {}", blockf);

        let path = Path::new(&filename);

        let mut bc = BookshelfCircuit::new();
        bc.read_blocknodes(path.with_file_name(blockf).as_path());
        for i in 0..bc.cells.len() {
            if !bc.cells[i].is_pad() {
                bc.cells[i].celltype = Celltype::Macro;
            }
        }
        bc.read_nets(path.with_file_name(netf).as_path());
        bc.read_pl(path.with_file_name(plf).as_path(), false);
        bc.unit_x = 1.0;
        bc.unit_y = 1.0;

        bc
    }

    pub fn read_blocknodes(&mut self, filepath: &Path) {
        let f = File::open(filepath).unwrap();
        let mut reader = BufReader::with_capacity(32000, f);

        let mut numsoft = 0;
        let mut numhard = 0;
        let mut numterm = 0;

        loop {
            let line = BookshelfCircuit::getline(&mut reader);
            match line {
                Ok(l) => {
                    if LDBG {
                        println!("Read nodes line {}", l);
                    }
                    if let Ok(ns) = scan_fmt!(&l, "NumSoftRectangularBlocks : {}", u32) {
                        println!("Got {} soft blocks", ns);
                        numsoft = ns;
                    }
                    // Assume hardrectangular has exactly four corners....  Gripe if not.
                    if let Ok((bname, corners, x0, y0, _x1, _y1, x2, y2, _x3, _y3)) = scan_fmt!(
                        &l,
                        "{} hardrectilinear {} ({}, {}) ({}, {}) ({}, {}) ({}, {})",
                        String,
                        u32,
                        f32,
                        f32,
                        f32,
                        f32,
                        f32,
                        f32,
                        f32,
                        f32
                    ) {
                        if LDBG {
                            println!("Got hard macro {}", bname);
                        }
                        if corners != 4 {
                            println!("Block {bname} does not has {corners} corners!");
                        }
                        let cn = self.find_cell(bname.clone());

                        let w = x2 - x0;
                        let h = y2 - y0;
                        let c = Cell {
                            name: bname,
                            w: w,
                            h: h,
                            original_w: w,
                            original_h: h,
                            min_aspect: 0.0,
                            max_aspect: 0.0,
                            pins: Vec::new(),
                            celltype: Celltype::Macro,
                            // terminal: false,
                            soft: None,
                            fixed_location: None,
                            // is_macro: false,
                            // is_soft: false,
                            can_rotate: false,
                            tag: 0,
                            contents: Vec::new(),
                            ..Default::default()
                        };
                        self.cells.push(c);
                        let cp = Point {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        };
                        self.cellpos.push(cp);
                        self.orient.push(Orientation::N);
                    }
                    if let Ok((bname, area, min_aspect, max_aspect)) =
                        scan_fmt!(&l, "{} softrectangular {} {} {}", String, f32, f32, f32)
                    {
                        let cn = self.find_cell(bname.clone());
                        let w = area.sqrt().trunc();
                        let h = (area / w).trunc() + 1.0; // Force integer sizing
                        let c = Cell {
                            name: bname,
                            w: w,
                            h: h,
                            original_w: w,
                            original_h: h,
                            min_aspect: min_aspect,
                            max_aspect: max_aspect,
                            pins: Vec::new(),
                            celltype: Celltype::Softmacro,
                            // terminal: false,
                            soft: None,
                            fixed_location: None,
                            // is_macro: true,
                            // is_soft: true,
                            can_rotate: true,
                            tag: 0,
                            contents: Vec::new(),
                            ..Default::default()
                        };
                        self.cells.push(c);
                        let cp = bbox::Point {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        };
                        self.cellpos.push(cp);
                        self.orient.push(Orientation::N);
                    }
                    if let Ok(tname) = scan_fmt!(&l, "{} terminal", String) {
                        if LDBG {
                            println!("Got terminal {}", tname);
                        }
                        let cn = self.find_cell(tname.clone());

                        self.cells.push(Cell {
                            name: tname,
                            w: 1.0,
                            h: 1.0,
                            original_w: 1.0,
                            original_h: 1.0,
                            min_aspect: 0.0,
                            max_aspect: 0.0,
                            pins: Vec::new(),
                            celltype: Celltype::Pad,
                            // terminal: true,
                            soft: None,
                            fixed_location: None,
                            // is_macro: false,
                            // is_soft: false,
                            can_rotate: true,
                            tag: 0,
                            contents: Vec::new(),
                            ..Default::default()
                        });
                        self.cellpos.push(Point {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        });
                        self.orient.push(Orientation::N);
                    }
                }
                _ => {
                    return;
                }
            }
        }
    }

    // The details have pin locations relative to the center,
    // whereas for most calculations, we use lower left of the
    // cell plus the dx/dy offset of the pin...
    // 20261121 fixing this, hope to calculate everything right.
    pub fn orient_cell(cell: &mut Cell, orient: Orientation) {
        // First -- put the cell into it's "unmodified" configuration
        cell.h = cell.original_h;
        cell.w = cell.original_w;
        for pin in &mut cell.pins {
            pin.dx = pin.details[0].dx;
            pin.dy = pin.details[0].dy;
        }

        if orient == Orientation::FN
            || orient == Orientation::S
            || orient == Orientation::E
            || orient == Orientation::FE
        {
            // Flip the X position of the pins
            // println!("Doing X reorientation for {}", orient);
            for pin in &mut cell.pins {
                pin.dx = -pin.details[0].dx;
                // println!("  pin {} moves to {}", pin.name, pin.dx);
            }
        } else {
            for pin in &mut cell.pins {
                pin.dx = pin.details[0].dx;
            }
        }

        if orient == Orientation::S
            || orient == Orientation::FS
            || orient == Orientation::FE
            || orient == Orientation::W
        {
            // Flip the X position of the pins
            for pin in &mut cell.pins {
                pin.dy = -pin.details[0].dy;
            }
        } else {
            for pin in &mut cell.pins {
                pin.dy = pin.details[0].dy;
            }
        }

        // Now potentially swap X and Y
        if orient == Orientation::E
            || orient == Orientation::FE
            || orient == Orientation::W
            || orient == Orientation::FW
        {
            cell.h = cell.original_w;
            cell.w = cell.original_h;
            for pin in &mut cell.pins {
                let old_dx = pin.dx;
                pin.dx = pin.dy;
                pin.dy = old_dx;
            }
        }

        // Now move the pins to use the offset
        let cx = cell.w / 2.0;
        let cy = cell.h / 2.0;
        for pin in &mut cell.pins {
            pin.dx += cx;
            pin.dy += cy;
        }
    }

    pub fn set_orientation(&mut self, cell_id: usize, orient: Orientation) {
        let mut cell = &mut self.cells[cell_id];
        BookshelfCircuit::orient_cell(&mut cell, orient);

        self.orient[cell_id] = orient;
    }
}

use crate::marklist;
use crate::marklist::MarkList;
use std::os::raw::{c_int, c_uint, c_ulong};

pub struct HyperParams {
    pub cellmark: marklist::MarkList,
    pub netmark: marklist::MarkList,
    pub horizontal: bool,
    pub split_point: f32,
    pub partition: Vec<c_int>,
    pub bias: f32,
    pub k: u32,
    pub term_prop: bool,
    pub passes: usize,
    pub seed: usize,
    pub edgeweight: usize, // Different edge weighting modes
}

impl HyperParams {
    pub fn new(ckt: &crate::bookshelf::BookshelfCircuit) -> HyperParams {
        HyperParams {
            cellmark: marklist::MarkList::new(ckt.cells.len()),
            netmark: marklist::MarkList::new(ckt.nets.len()),
            horizontal: false,
            split_point: 0.0,
            partition: vec![-1; ckt.cells.len()],
            bias: 0.5,
            k: 2,
            term_prop: true,
            passes: 1,
            seed: 8675309,
            edgeweight: 0,
        }
    }
}

// pub struct HyperGraph {
//     pub vtxwt: Vec<c_int>,
//     pub hewt: Vec<c_int>,
//     pub part: Vec<c_int>,
//     pub eind: Vec<c_ulong>,
//     pub eptr: Vec<c_uint>,
// }
// use metapartition::hypergraph::HyperGraph;
use hypergraph::HyperGraph;

pub fn hypergraph(
    ckt: &BookshelfCircuit,
    cells: &Vec<usize>,
    params: &mut HyperParams,
) -> HyperGraph {
    HyperGraph {
        vtxwt: Vec::new(),
        hewt: Vec::new(),
        part: Vec::new(),
        eind: Vec::new(),
        eptr: Vec::new(),
    }
}

impl BookshelfCircuit {
    // pub fn new() -> HyperGraph {
    //     HyperGraph {
    //         vtxwt: Vec::new(),
    //         hewt: Vec::new(),
    //         part: Vec::new(),
    //         eind: Vec::new(),
    //         eptr: Vec::new()
    //     }
    // }
    pub fn clean_list(list: &Vec<usize>) -> Vec<usize> {
        let mut rv = Vec::new();
        for i in 0..list.len() {
            if i == 0 || list[i] != list[i - 1] {
                rv.push(list[i]);
            }
        }

        rv
    }
    pub fn cells_unique(&self, net_id: usize) -> Vec<usize> {
        let mut rv = Vec::new();

        for pr in &self.nets[net_id].pins {
            rv.push(pr.parent_cell);
        }
        rv.sort();

        BookshelfCircuit::clean_list(&rv)
    }
    pub fn build_graph(&self, cells: &Vec<usize>, params: &mut HyperParams) -> HyperGraph {
        params.cellmark.clear();
        params.netmark.clear();
        // println!("Split {} cells, total weight {}", cells.len(), ckt.cellweights(cells));
        let mut warned = false;

        let mut hg = HyperGraph::new();

        for i in 0..cells.len() {
            if params.cellmark.marked[cells[i]] {
                println!("Cell already marked!");
            }
            params.cellmark.mark(cells[i]);
            let cell_id = params.cellmark.list[i];
            // Mark all connected nets

            let cell = &self.cells[cell_id];
            // println!("Marking cell {} with {} pins", cell.name, cell.pins.len());
            for pininstance in &cell.pins {
                let net_id = pininstance.parent_net;
                params.netmark.mark(net_id);
            }
        }
        // println!("Marked {} nets", params.netmark.list.len());
        let mut cardinality = vec![0; params.netmark.list.len()];
        let mut sinks = vec![false; params.netmark.list.len()];
        let mut sources = vec![false; params.netmark.list.len()];

        // let mut propagated = 0;

        for net_id in &params.netmark.list {
            // println!(" Marked net {} {}", nidx, ckt.nets[*nidx].name);
            let mut cell_ids = self.cells_unique(*net_id);

            for cell_id in &cell_ids {
                // println!("  Ref cell {} marked: {}", pr.parentCell, cellmark.marked[pr.parentCell]);
                if params.cellmark.marked[*cell_id] {
                    cardinality[params.netmark.index[*net_id]] =
                        cardinality[params.netmark.index[*net_id]] + 1;
                    // cell_ids.push(pr.parent_cell);
                } else {
                    if params.term_prop {
                        // let (px, py) = self.pinloc(pr);
                        let px = self.cellpos[*cell_id].x;
                        let py = self.cellpos[*cell_id].y;
                        // Check with horizontal, vertical, set the sinks
                        let split_value;
                        if params.horizontal {
                            split_value = py;
                        } else {
                            split_value = px;
                        }

                        if split_value < params.split_point {
                            sources[params.netmark.index[*net_id]] = true;
                        } else {
                            sinks[params.netmark.index[*net_id]] = true;
                        }
                    }
                }
            }

            // Deduplicate cell IDs -- might have a cell that has multiple pins
            // for the same net, and that screws up the hypergraph partitioners.
            // Seems to happen a lot on the IBM HB+ benchmarks.
            // cell_ids.sort();
            // let cell_ids = BookshelfCircuit::clean_list(&cell_ids);
            if cell_ids.len() != cardinality[params.netmark.index[*net_id]] {
                // println!("DUPLICATE PIN {}", self.nets[*net_id].name);
                cardinality[params.netmark.index[*net_id]] = cell_ids.len();
            }
            // Add to propagated if we need to
            if cardinality[params.netmark.index[*net_id]] == 0 {
                if !warned {
                    println!("Net {} was marked, but not detected", net_id);
                    warned = true;

                    for cell_id in 0..cells.len() {
                        for pininstance in &self.cells[cell_id].pins {
                            if *net_id == pininstance.parent_net {
                                println!(
                                    "FOUND cell {} mark {}",
                                    cell_id, params.cellmark.marked[cell_id]
                                );
                            }
                        }
                    }
                }
            }
        }
        //let mut vtxwt: Vec<c_int> = Vec::new();
        //let mut hewt: Vec<c_int> = Vec::new();
        //let mut part: Vec<c_int> = Vec::new();
        hg.vtxwt.clear();
        hg.hewt.clear();
        hg.part.clear();

        // Put the cells onto the list
        let mut tot_area = 0.0;
        for cell_id in &params.cellmark.list {
            let cell = &self.cells[*cell_id];
            hg.vtxwt.push(cell.area() as c_int);
            tot_area = tot_area + cell.area();
            // vtxwt.push(1 as c_int);
            // println!("Added cell  {} index {} h {} w {}", cell.name, *c, cell.h, cell.w);
            hg.part.push(-1);
        }

        // Fixed source and sink vertex IDs
        // These are only used if terminal propagation is enabled
        let mut src_id = 0;
        let mut sink_id = 0;
        if params.term_prop {
            src_id = hg.vtxwt.len();
            hg.vtxwt.push(1);
            hg.part.push(0);
            sink_id = hg.vtxwt.len();
            hg.vtxwt.push(1);
            hg.part.push(1);
        }

        // println!("Partitioner total vtxw area: {} with {} marked cells", tot_area, params.cellmark.list.len());

        // Now go through the nets -- and we'll add sinks and sources as we
        // go along as needed
        // let mut eind: Vec<c_ulong> = Vec::new();
        hg.eind.clear();
        let mut totfix = 0;
        hg.eind.push(0 as c_ulong);
        // let mut eptr: Vec<c_uint> = Vec::new();
        let mut tot_prop = 0;
        for net_id in &params.netmark.list {
            let mut card = 0;

            let mut cell_ids = self.cells_unique(*net_id);

            for cell_id in &cell_ids {
                if params.cellmark.marked[*cell_id] {
                    hg.eptr.push(params.cellmark.index[*cell_id] as c_uint);
                    card = card + 1;
                }
            }
            // let mut wt = 10;
            // if sources[params.netmark.index[*net_id]] || sinks[params.netmark.index[*net_id]] {
            //     wt = 2;
            // }
            // if card < 3 {
            //     wt = wt + 1;
            // }
            match params.edgeweight {
                0 => {
                    hg.hewt.push(1 as c_int);
                }
                1 => {
                    if sources[params.netmark.index[*net_id]]
                        || sinks[params.netmark.index[*net_id]]
                    {
                        hg.hewt.push(6 as c_int);
                    } else {
                        hg.hewt.push(5 as c_int);
                    }
                }
                _ => {
                    hg.hewt.push(1 as c_int);
                }
            }

            // Maybe push the source and sink -- and add vertex weights of zero
            // for these, and make them partition location -1
            if params.term_prop {
                if sources[params.netmark.index[*net_id]] {
                    // hg.eptr.push(hg.vtxwt.len() as u32);
                    hg.eptr.push(src_id as u32);
                    //hg.part.push(0);
                    //hg.vtxwt.push(1);
                    totfix = totfix + 1;
                    card = card + 1;
                    tot_prop = tot_prop + 1;
                }
                if sinks[params.netmark.index[*net_id]] {
                    //hg.eptr.push(hg.vtxwt.len() as u32);
                    hg.eptr.push(sink_id as u32);
                    //hg.part.push(1);
                    //hg.vtxwt.push(1);
                    totfix = totfix + 1;
                    card = card + 1;
                    tot_prop = tot_prop + 1;
                }
            }

            // Now push the eptr that ends this (it'll be the eptr for the next net)
            hg.eind.push(hg.eptr.len() as c_ulong);
            if card < 2 && params.term_prop && !warned {
                println!(
                    "Cardinality {} net {} source {} sink {}",
                    card,
                    params.netmark.index[*net_id],
                    sources[params.netmark.index[*net_id]],
                    sinks[params.netmark.index[*net_id]]
                );
                warned = true;
            }
        }
        // println!("{} propagated terminals", tot_prop);
        hg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {}
}
