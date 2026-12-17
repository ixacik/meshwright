"""Rebuild the soft goods below the marker in laundry.mesh. Dimensions in mm."""
from math import cos, exp, pi, sin, tau
from pathlib import Path

src = Path(__file__).with_name('laundry.mesh')
start = '# Drapery from laundry_folds.py'
base = src.read_text().split(start)[0]
lines = [start]


def fmt(a):
    return str(round(a / 1000, 6))


def pt(*v):
    return '[' + ','.join(map(fmt, v)) + ']'


def grid(name, rows, back, material, res):
    cage = ',\n    '.join('[' + ','.join(pt(*p) for p in row) + ']' for row in rows)
    lines.append(f'{name} = patch([\n    {cage}],{pt(*back)},resolution={res}).material({material})')


def loft(name, rings, material):
    sections = ',\n    '.join('[' + fmt(y) + ',[' + ','.join(pt(*p) for p in ring) + ']]'
                             for y, ring in rings)
    lines.append(f'{name} = profile_loft([\n    {sections}]).material({material})')


def drape(name, z, left, right, length, back, cloth, seed, wave, bands):
    # The ridge wraps the rod. Matched waves keep the two sides from crossing,
    # even as the bottom edges skew and the selvedges curl away from each other.
    fold = [[(x, 878 + 6*cos(p), z + 6*sin(p)) for p in (-1.57, -1.23, -.76, 0, .76, 1.23, 1.57)]
            for x in (left, right)]
    grid(name + '_crease', fold, (0, -3.6, 0), cloth, [14, 8])
    for side, drop, tag in [(1, length, 'front'), (-1, back, 'back')]:
        def row(t, lift=0, extra=0):
            points = []
            for n in range(29):
                u = n / 28
                fall = 1 - (1-t)**4
                a = tau * (u + .026*sin(5*u + seed + 4*t) + .014*cos(9*u + 7*t))
                d = wave * (.85*sin(4*a + seed) + .5*sin(7*a + .8*t) + .42*cos(2*a + 2.6*t))
                d += 3*sin(t*16 + u*7 + seed)*sin(t*pi)
                y = 878 - t*drop + lift + t**3*(9*cos(7*u + seed) + 4*sin(27*u + seed)
                                                 + 31*(u-.5)*sin(seed))
                x = left + (right-left)*u + fall*(6*sin(2.4*t + seed) + 5*cos(4*t + u*5 + seed))
                depth = z + side*(6 + extra + fall*(7 + 4*cos(u*8 + t*4))) + d*fall
                points.append((x, y, depth))
            return points

        part = name + '_' + tag
        grid(part, [row(i/14) for i in range(15)], (0, 0, -side*3.2), cloth, [56, 28])
        for k, (height, width, material) in enumerate(bands):
            trim = [row(1 - h/drop, extra=1.6) for h in (height+width, height+width/2, height)]
            grid(f'{part}_band{k}', trim, (0, 0, -side*2.7), material, [56, 2])


border = [(0, 12, 'lr_oat'), (39, 5, 'lr_stripe'), (50, 16, 'lr_stripe'), (72, 4, 'lr_stripe')]
denim = [(0, 17, 'lr_selvedge'), (18, 2, 'lr_stitch')]
drape('lr_towel', 1480, 1953, 2345, 394, 433, 'lr_cream', 1.8, 11, border)
drape('lr_pants_left', 1600, 1956, 2130, 617, 565, 'lr_denim', 1.2, 8, denim)
drape('lr_pants_right', 1600, 2158, 2340, 638, 581, 'lr_denim', 1.5, 8, denim)
drape('lr_tee', 1720, 1970, 2341, 485, 418, 'lr_ash', 3.3, 12, [(0, 15, 'lr_ash')])
drape('lr_towel_end', 1960, 1966, 2350, 507, 464, 'lr_sage', 6.9, 10,
      [(0, 12, 'lr_stripe'), (36, 7, 'lr_cream'), (51, 7, 'lr_cream')])


# A wrap robe in looped terry. Use the same section for the shell, binding,
# shawl collar, pockets and belt, so sewn edges follow the underlying pleats.
# Height, half width, depth, sideways drift and gathering amplitude.
cut = [
    (162, 137, 52, -6, 12), (199, 139, 53, -7, 13), (333, 133, 50, -3, 12),
    (522, 123, 47, 5, 11), (628, 111, 44, 4, 9), (676, 99, 39, 3, 6),
    (710, 105, 43, 3, 8), (756, 124, 51, 2, 10), (893, 135, 49, 0, 8),
    (991, 146, 40, 0, 7), (1034, 171, 27, 0, 4), (1051, 176, 31, 0, 4),
    (1071, 132, 30, 0, 3), (1088, 83, 25, 0, 2), (1102, 45, 20, 0, 1),
    (1109, 29, 15, 0, 1),
]


def outline(y):
    for lo, hi in zip(cut, cut[1:]):
        if y <= hi[0]:
            t = (y-lo[0]) / (hi[0]-lo[0])
            return [a + (b-a)*t for a, b in zip(lo[1:], hi[1:])]
    return cut[-1][1:]


def robe(y, a, lift=0):
    width, depth, drift, amplitude = outline(y)
    u, v = sin(a), cos(a)
    bias = sin(.009*y + 3*a)
    gather = 10*a + .85*bias + 1.4*sin(3*a + y*.004)
    fold = amplitude * (.76*sin(gather) + .32*cos(17*a + y*.008) + .39*sin(6*a - y*.006))
    fold += 4.7 * exp(-((y-706)/102)**2) * sin(y*.09 + 3*a + 3*bias)
    x = 1846 + 4*sin(y*.008) - v*(depth + fold + lift)
    z = 1780 + drift + u*(width + fold*.38 + lift)
    # Recess the open V behind the shawl without moving its facing.
    if y > 842 and v > 0 and not lift:
        opening = min(1, (y-842)/170) * min(1, (1110-y)/56)
        x += 18*opening*exp(-(u/.21)**2)
    return x, y, z


def shell(name, heights, lift, material):
    rings = []
    for y in heights:
        ring = []
        for i in range(80):
            a = tau*i/80
            x, _, z = robe(y, a, lift)
            ring.append((x, z))
        rings.append((y, ring))
    loft(name, rings, material)


shell('lr_robe', sorted({y for y, *_ in cut} | set(range(220, 1030, 44)) | set(range(605, 805, 18))), 0, 'lr_peach')
shell('lr_robe_hem', [161, 166, 181, 184], 1.7, 'lr_binding')


def facing(name, stations, material, lift, thickness, resolution):
    # Stations run from neck to hem. The last two columns give angular
    # position and half width on the front of the garment.
    rows = []
    for y, center, width in stations:
        rows.append([robe(y, center + width*t, lift + min(2.8, 8*width)*(1-t*t))
                     for t in (i/5 for i in range(-5, 6))])
    grid(name, rows, (thickness, 0, 0), material, resolution)


def interpolate(keys, step):
    result = []
    for p, q in zip(keys, keys[1:]):
        n = max(1, round(abs(p[0]-q[0])/step))
        result.extend(tuple(a + (b-a)*i/n for a, b in zip(p, q)) for i in range(n))
    return result + [keys[-1]]


under = [(1107, -.58, .48), (1082, -.69, .41), (1044, -.42, .15),
         (946, -.31, .17), (848, -.18, .16), (781, .05, .14)]
over = [(1107, .57, .48), (1082, .67, .42), (1044, .41, .15),
        (962, .32, .17), (853, .15, .16), (770, -.1, .17), (676, -.43, .14),
        (524, -.34, .12), (371, -.32, .12), (250, -.29, .11), (162, -.22, .11)]
for tag, keys, lift in [('inner', under, 6), ('shawl', over, 10)]:
    roll = interpolate(keys, 14)
    facing('lr_robe_' + tag, roll, 'lr_binding', lift, 10, [14, len(roll)*2])
    welt = [(y, a + .78*w, .08*w) for y, a, w in roll]
    facing('lr_robe_' + tag + '_welt', welt, 'lr_piping', lift+2.6, 3, [3, len(roll)*2])

pocket = [(585, .44, .36), (548, .445, .365), (459, .46, .36), (450, .46, .33), (445, .46, .27)]
facing('lr_robe_pocket', interpolate(pocket, 14), 'lr_peach', 5, 7, [20, 25])
facing('lr_robe_pocket_fold', [(589, .44, .36), (580, .44, .36), (570, .44, .36)],
       'lr_binding', 8, 6, [20, 4])

# Let the sleeves follow the hanger then fall at different angles, with
# diagonal compression wrinkles inside each elbow and turned-back cuffs.
for side, tag, bottom in [(-1, 'sleeve', 477), (1, 'sleeve_folded', 511)]:
    sleeve = [(bottom, 1794, 128, 32, 36), (bottom+51, 1790, 132, 35, 38),
              (626, 1798, 141, 37, 39), (731, 1812, 153, 43, 39),
              (839, 1826, 151, 42, 40), (966, 1840, 144, 43, 43),
              (1029, 1845, 139, 32, 37), (1044, 1846, 132, 25, 34),
              (1054, 1846, 122, 18, 27), (1060, 1846, 116, 10, 15)]

    def arm(part, stations, lift, material):
        rings = []
        for y, x, offset, rx, rz in stations:
            ring = []
            for i in range(48):
                a = tau*i/48
                d = 3.2*sin(6*a + 2*sin(.012*y + a) + side) + 1.8*cos(9*a - .014*y)
                d += exp(-((y-737)/104)**2) * (4+3*cos(a))*sin(.078*y + 3*sin(a) + side)
                ring.append((x + side*4 + (rx+d+lift)*cos(a),
                             1780 + side*(offset + (rz+d+lift)*sin(a))))
            rings.append((y, ring))
        loft('lr_robe_' + tag + part, rings, material)

    arm('', interpolate(sleeve, 23), 0, 'lr_peach')
    cuff = interpolate(sleeve[:2], 12)
    arm('_cuff', cuff, 2.6, 'lr_binding')
    arm('_welt', interpolate(cuff[-2:], 4)[-2:], 3.3, 'lr_piping')

shell('lr_robe_sash', [657, 661, 676, 691, 695], 7, 'lr_binding')
for tag, ys, size, offset, mat in [
    ('label', [1024, 1018, 1011, 1005], .105, 3.4, 'lr_oat'),
    ('label_bar', [1021, 1019], .08, 4.2, 'lr_binding'),
]:
    rows = []
    for y in ys:
        row = []
        for i in range(-5, 6):
            x, _, z = robe(y, size*i/5)
            row.append((x-offset, y, z))
        rows.append(row)
    grid('lr_robe_' + tag, rows, (4, 0, 0), mat, [12, 4])

lines.append("""lr_robe_knot = ellipsoid([24mm,22mm,30mm]).offset(1784mm,652mm,1752mm).material(lr_binding)
lr_robe_tuck = profile_sweep([[1790mm,694mm,1730mm],[1764mm,683mm,1743mm],[1764mm,668mm,1757mm],[1784mm,651mm,1776mm]],
    [[0,[28mm,10mm,4mm]],[.5,[32mm,12mm,5mm]],[1,[30mm,10mm,4mm]]],up=[0,0,1],twist=-28).material(lr_peach)
lr_robe_belt = profile_sweep([[1780mm,676mm,1744mm],[1764mm,637mm,1726mm],[1768mm,573mm,1723mm],
    [1761mm,484mm,1735mm],[1754mm,391mm,1737mm],[1761mm,328mm,1746mm]],
    [[0,[26mm,9mm,3mm]],[.4,[35mm,8mm,3mm]],[1,[34mm,7mm,3mm]]],up=[0,0,1],twist=38).material(lr_binding)
lr_robe_belt_tail = profile_sweep([[1779mm,673mm,1763mm],[1762mm,632mm,1780mm],[1763mm,566mm,1788mm],
    [1755mm,500mm,1781mm],[1756mm,431mm,1796mm]],
    [[0,[30mm,9mm,3mm]],[.24,[35mm,9mm,4mm]],[1,[33mm,7mm,3mm]]],up=[0,0,1],twist=-32).material(lr_binding)""")
src.write_text(base + '\n'.join(lines) + '\n')
