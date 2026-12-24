"""Small shared pieces used by several module families."""
from .geo import Part

TRIM = "KO_Trim"


def meta(size, anchor, seams, jitter=1.0):
    """Module metadata: nominal size (x, y-up, depth) in metres, anchor text, seam planes for jitter."""
    return {"size": list(size), "anchor": anchor, "seams": seams, "jitter": jitter}


def bay_seams(W, H):
    return [("x", 0.0), ("x", W), ("z", 0.0), ("z", H)]


def glass_quad(p: Part, xa, xb, za, zb, y):
    """Quad in the XZ plane facing +Y."""
    p.poly([(xa, y, za), (xa, y, zb), (xb, y, zb), (xb, y, za)])


def sill(mb, P, x0, x1, z_top, back, h, proj, ext, slope=0.02):
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as p:
        prof = [(-back, z_top - h), (proj, z_top - h), (proj, z_top - slope), (0.0, z_top), (-back, z_top)]
        p.prism(prof, "x", x0 - ext, x1 + ext)


def sash_set(mb, P, x0, x1, z0, z1, y_r, glass_mat, fw, fd, cfg):
    """Box frame + two hung sashes with glazing bars + one glass quad (its own surface)."""
    sb = cfg["sash_bar_w"]
    mr = cfg["meeting_rail_h"]
    gbw = cfg["glazing_bar_w"]
    gbd = cfg["glazing_bar_d"]
    nx = cfg["panes_x"]
    ny = cfg["panes_y_per_sash"]
    small = P["bevel"]["small"]
    with mb.part(TRIM, ("trim", "wood_painted", "z"), bevel=small) as p:
        p.box(x0, y_r - fd / 2, z0, x0 + fw, y_r + fd / 2, z1)
        p.box(x1 - fw, y_r - fd / 2, z0, x1, y_r + fd / 2, z1)
    with mb.part(TRIM, ("trim", "wood_painted", "x"), bevel=small) as p:
        p.box(x0 + fw, y_r - fd / 2, z0, x1 - fw, y_r + fd / 2, z0 + fw)
        p.box(x0 + fw, y_r - fd / 2, z1 - fw, x1 - fw, y_r + fd / 2, z1)
    ix0, ix1, iz0, iz1 = x0 + fw, x1 - fw, z0 + fw, z1 - fw
    mid = (iz0 + iz1) / 2
    sashes = [(iz0, mid + mr / 2, y_r - 0.012, 1.5), (mid - mr / 2, iz1, y_r + cfg["upper_sash_forward"], 1.0)]
    d = gbd * 1.25
    for (za, zb, yc, bottom_scale) in sashes:
        with mb.part(TRIM, ("trim", "wood_painted", "z")) as p:
            p.box(ix0, yc - d / 2, za, ix0 + sb, yc + d / 2, zb)
            p.box(ix1 - sb, yc - d / 2, za, ix1, yc + d / 2, zb)
            for k in range(1, nx):
                x = ix0 + sb + (ix1 - ix0 - 2 * sb) * k / nx
                p.box(x - gbw / 2, yc - gbd / 2, za + sb, x + gbw / 2, yc + gbd / 2, zb - sb, skip=("+z", "-z"))
        with mb.part(TRIM, ("trim", "wood_painted", "x")) as p:
            p.box(ix0 + sb, yc - d / 2, za, ix1 - sb, yc + d / 2, za + sb * bottom_scale)
            p.box(ix0 + sb, yc - d / 2, zb - sb, ix1 - sb, yc + d / 2, zb)
            z_in0, z_in1 = za + sb * bottom_scale, zb - sb
            for k in range(1, ny):
                z = z_in0 + (z_in1 - z_in0) * k / ny
                p.box(ix0 + sb, yc - gbd / 2, z - gbw / 2, ix1 - sb, yc + gbd / 2, z + gbw / 2, skip=("+x", "-x"))
    with mb.part(glass_mat, ("box", 1.0), closed=False) as p:
        glass_quad(p, ix0, ix1, iz0, iz1, y_r - fd / 2 + 0.004)
