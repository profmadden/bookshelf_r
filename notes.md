### 20241004

Got PL file reading working. That was easy.  Now to
compute HPWL, and see if it matches what I think it
should match...

### 20241107

Added in SCL file reading, so that I've got the rows.
Moved the XY location out of the cell structure, will
use cellpos (or maybe convert to location?).  Perhaps
have a separate orientation vector?  Yeah, probably
a good idea.

Computing HPWL correctly, so it's all loaded in OK.
May be time to start working on fsdc_r.

### 20250411

Fixing up the hypergraph creator, so that it doesn't
add in extra terminals if terminal propagation is
turned off.

### 20250425

Adding in some more fields, so that I can handle
cell orientation, flips, and so on.  Added a refpos
structure, reference locations.  Should switch from
using the pstools location to bookshelf location,
avoids a potential dependency.  Will add some display
built-ins to generate printable text for cells, pins,
nets, and so on.  There's a bunch of utility functions
that would be nice to have, let's get them in today....

On second thought -- I'll keep bbox and point from
PStools.  Library is being brought in to do circuit
renders, so we'll have those, and convenient to have
all the code on the same platform.

But... might wind up with 3D points?  And 3D
bounding boxes?  Hmmmm.

### 20250902

Finally adding in cell orientation.  Annoying, man,
totally annoying.

### 20260322

Adding in support for soft macro blocks.  Might want
to have the Bookshelf aux reader figure out if it's
a block packing problem, or a mixed size standard
cell problem.  With standard cell, we have rows, and
a fixed core.  With block packing, might have different
aspect ratio requests, with the placement area
being reshaped considerably (and the locations of
pads also changing).

Also should move from using the PSTools box, to a
3D box (handy for 3D placement).  Default box will
be with a Z location from 0.0 to 1.0.

### 20260601

Modified the hypergraph construction, to eliminate
duplicate vertices on a net (the IBM HB+ has
nets that have multiple pins on the same cell).
Required modifying the terminal propagation to use
the block location, rather than the pin location.
Should be OK.

Pushing, and this might clear up the errors generated
in fsdc_r for the IBM HB+.

### 20261121

Cleaning up the pin DX/DY stuff, with block rotation.
May have pin locations misaligned for old ICCAD04
benchmarks (there was a change from DXDY being origin,
versus center of cell or block).  Looks better now.

Adding in function to display a net.
---
Now have some good display routines.  Can show macro
and pad pins, displaying a net will label each of the
pins, along with the net HPWL.

### 20261222

Will do some surgery - add in weighting for nets,
potential external fixed bounding box on each
net (useful to track pins outside a set of cells
that are being optimized).  For example, if we
cluster a subset of cells to feed them into a
hierarchical placement step, the cells and pins outside
of the subset might have more than one external
"fixed" pin.  So -- a bounding box makes sense.

Individual blocks will get a type (standard cell,
macro, group, pad), and blocks will be able to have
a list of contents (if it's a cluster, then the contents
will be a list of the block IDs).

I'll update the rendering to add a corner stripe that
indicates block orientation, N, S, E, W, FN, FS, FE, FW.

This will break a bunch of stuff, particularly in
legalize and fscr_r, so I'll have to fix that.

