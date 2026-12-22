"""Original-mark terminal adaptation, never a replacement Autoference logo."""
import atexit
import base64
from functools import lru_cache
from importlib.resources import files
import math
import os
import re
import secrets
import sys
import xml.etree.ElementTree as ET

ASSETS=files("orbitaal_tui").joinpath("brand")

def polygon(path):
    """Sample the canonical reconstruction's absolute M/L/Q/Z path geometry."""
    tokens=re.findall(r"[MLQZ]|-?\d+(?:\.\d+)?",path)
    points=[];i=0
    while i<len(tokens):
        command=tokens[i];i+=1
        if command in ("M","L"):
            points.append((float(tokens[i]),float(tokens[i+1])));i+=2
        elif command=="Q":
            a=points[-1];b=(float(tokens[i]),float(tokens[i+1]));c=(float(tokens[i+2]),float(tokens[i+3]));i+=4
            for j in range(1,17):
                t=j/16;u=1-t
                points.append((u*u*a[0]+2*u*t*b[0]+t*t*c[0],u*u*a[1]+2*u*t*b[1]+t*t*c[1]))
        elif command=="Z": break
        else: raise ValueError("Unsupported original-mark path")
    return points

def inside(poly,x,y):
    hit=False;previous=poly[-1]
    for current in poly:
        x1,y1=previous;x2,y2=current
        if (y1>y)!=(y2>y) and x<(x2-x1)*(y-y1)/(y2-y1)+x1: hit=not hit
        previous=current
    return hit

@lru_cache(maxsize=3)
def brand_geometry(size):
    if size not in (20,28,40): raise ValueError("Unsupported terminal mark size")
    root=ET.fromstring(ASSETS.joinpath("mark-original.svg").read_text(encoding="utf-8"))
    ns={"s":"http://www.w3.org/2000/svg"}
    group=root.find("s:g",ns);paths=group.findall("s:path",ns);circles=root.findall("s:circle",ns)
    if len(paths)!=4 or len(circles)!=3: raise ValueError("Original mark geometry changed; review derivative")
    polys=[polygon(p.attrib["d"]) for p in paths]
    nodes=[tuple(float(c.attrib[k]) for k in ("cx","cy","r")) for c in circles]
    # One maximum particle diameter of clear space around the original mark.
    margin=2*max(r for x,y,r in nodes)
    xmin=min(x-r for x,y,r in nodes);xmax=max(x+r for x,y,r in nodes)
    ymin=min(y-r for x,y,r in nodes);ymax=max(y+r for x,y,r in nodes)
    side=max(xmax-xmin,ymax-ymin)+2*margin
    left=(xmin+xmax-side)/2;top=(ymin+ymax-side)/2
    colors=(root.find("s:rect",ns).attrib["fill"],)+(group.attrib["fill"],)*4+tuple(c.attrib["fill"] for c in circles)
    rows=[]
    for row in range(size):
        y=top+(row+.5)*side/size
        result=[]
        for col in range(size):
            x=left+(col+.5)*side/size
            value=0
            for i,poly in enumerate(polys,1):
                if inside(poly,x,y): value=i
            for i,(cx,cy,r) in enumerate(nodes,5):
                if (x-cx)**2+(y-cy)**2<=r*r: value=i
            result.append(value)
        rows.append(tuple(result))
    return tuple(rows),colors

def orbital_ease(t):
    """Invert the canonical cubic-bezier(.16,.84,.24,1) by bisection."""
    t=max(0.,min(1.,t))
    if t in (0.,1.): return t
    lo=0.;hi=1.
    for _ in range(16):
        u=(lo+hi)/2;v=1-u
        x=3*v*v*u*.16+3*v*u*u*.24+u**3
        if x<t:lo=u
        else:hi=u
    u=(lo+hi)/2;v=1-u
    return 3*v*v*u*.84+3*v*u*u+u**3

def frame_grid(size,progress=1.):
    grid,colors=brand_geometry(size)
    if progress>=1: return grid
    progress=max(0.,progress)
    result=[[0]*size for _ in range(size)]
    # Finite brand-only animation: particles arrive, bond appears, blades sweep.
    # This time coordinate is never used for research progress.
    travel=1-orbital_ease(min(1.,progress/.55))
    offsets={5:(0,-1),6:(1,.4),7:(-1,.7)}
    for y,row in enumerate(grid):
        for x,v in enumerate(row):
            if v>=5:
                dx,dy=offsets[v]
                xx=x+round(dx*size*.14*travel);yy=y+round(dy*size*.14*travel)
                if 0<=xx<size and 0<=yy<size:result[yy][xx]=v
            elif v==4 and progress>=.50:
                if y/size<=orbital_ease((progress-.50)/.25):result[y][x]=v
            elif 1<=v<=3:
                start=.72+(v-1)*.055
                if progress>=start and x/size<=orbital_ease((progress-start)/(1-start)):
                    result[y][x]=v
    return tuple(tuple(r) for r in result)

def render_brand(prefs,width=80,progress=1.):
    from rich.text import Text
    size=20 if width<110 else 28
    grid,colors=brand_geometry(size);grid=frame_grid(size,progress)
    out=Text()
    # Reserve navigation, content borders, padding and the scrollbar.
    # Wrap the wordmark's subtitle explicitly, not the sampled image rows.
    available=max(20,width-(24 if width<110 else 28)-7)
    stacked=available<size+2+len("Autonomous Inference")
    text_rows={} if stacked else {size//4-2:("BaryonOS","bold"),
                                  size//4:("Autoference","bold")}
    if not stacked:
        if available>=size+2+len("Autonomous Inference Research"):
            text_rows[size//4+1]=("Autonomous Inference Research","")
        else:
            text_rows[size//4+1]=("Autonomous Inference","")
            text_rows[size//4+2]=("Research","")
    for y in range(0,size,2):
        for x in range(size):
            top,bottom=grid[y][x],grid[y+1][x]
            if prefs.ascii_only:
                out.append("O" if max(top,bottom)>=5 else "#" if top and bottom else "." if top or bottom else " ")
            elif prefs.theme=="contrast" or prefs.neutral:
                out.append("█" if top and bottom else "▀" if top else "▄" if bottom else " ")
            elif colors[top]==colors[bottom]:
                out.append(" ",style="on "+colors[top])
            else:out.append("▀",style=colors[top]+" on "+colors[bottom])
        if y//2 in text_rows:
            text,style=text_rows[y//2];out.append("  "+text,style=style)
        if y<size-2:out.append("\n")
    if stacked:
        out.append("\nBaryonOS\nAutoference",style="bold")
        out.append("\nAutonomous Inference\nResearch")
    return out

# The Kitty graphics protocol's first row/column diacritics, in table order.
DIACRITICS=(0x305,0x30d,0x30e,0x310,0x312,0x33d,0x33e,0x33f,0x346,0x34a,0x34b,0x34c,0x350,0x351,0x352,0x357,
            0x35b,0x363,0x364,0x365,0x366,0x367,0x368,0x369,0x36a,0x36b,0x36c,0x36d,0x36e,0x36f,0x483,0x484,
            0x485,0x486,0x487,0x592,0x593,0x594,0x595,0x597,0x598,0x599,0x59c,0x59d,0x59e,0x59f,0x5a0,0x5a1)
# Nine rows of two-to-one cells hold the 2231x886 derived raster in 45 columns.
GRAPHIC_ROWS,GRAPHIC_COLUMNS=9,45

# A normal query, then a feature query for Unicode placeholders, then the
# device attributes request every terminal answers: no reply is a refusal.
QUERY="\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b_Ga=q,i=32,e=T,U=1\x1b\\\x1b[c"

def placeholders_supported(stream,source,named):
    """Ask the terminal itself; its name alone does not promise placeholders.

    Only TERM names the terminal: each emulator sets its own, while other
    variables are inherited by an emulator started from another one.
    """
    import select,termios,time,tty
    fd=source.fileno();saved=termios.tcgetattr(fd);reply=b""
    try:
        tty.setcbreak(fd)
        stream.write(QUERY);stream.flush()
        until=time.monotonic()+1
        while (not re.search(rb"\x1b\[\?[0-9;]*c",reply)
               and select.select([fd],[],[],max(0,until-time.monotonic()))[0]):
            reply+=os.read(fd,4096)
    finally:
        termios.tcsetattr(fd,termios.TCSANOW,saved)
    replies=[set(keys.split(b",")) for keys in re.findall(rb"\x1b_G([^;\x1b]*);OK",reply)]
    for keys in replies:
        if {b"i=32",b"e=T"}<=keys:
            return b"U=1" in keys
    # Feature queries are recent; Kitty itself has long drawn placeholders.
    return named and {b"i=31"} in replies

class HalfBlocks:
    """The logo as colored half blocks, prepared for every widget width up to 80.

    The colors are a recording of what the former image library drew for the
    same nine rows, so a terminal without a graphics protocol shows what it
    showed before, and nothing is resized or decoded at run time.
    """
    ROWS,WIDEST=9,80
    def __init__(self):
        import zlib
        self.colors=zlib.decompress(ASSETS.joinpath("original-logo-halfblocks.bin").read_bytes())
        if len(self.colors)!=6*self.ROWS*self.WIDEST*(self.WIDEST+1)//2:
            raise ValueError("Prepared half blocks are incomplete")
    def __rich_console__(self,console,options):
        from rich.color import Color
        from rich.segment import Segment
        from rich.style import Style
        width=max(1,min(options.max_width,self.WIDEST))
        # Six bytes per cell (upper then lower color), widths stored in ascending order.
        at=6*self.ROWS*width*(width-1)//2
        for _ in range(self.ROWS):
            for cell in range(at,at+6*width,6):
                upper,lower=self.colors[cell:cell+3],self.colors[cell+3:cell+6]
                yield Segment("\u2580",Style(color=Color.from_rgb(*upper),bgcolor=Color.from_rgb(*lower)))
            yield Segment("\n");at+=6*width

def prepare_graphic(mode,environ=None,stream=None,source=None):
    """Prepare the original raster for the terminal without an image library.

    Runs before Textual takes terminal ownership. A terminal that confirms
    the Kitty graphics protocol decodes and scales the packaged PNG itself,
    and the widget is plain placeholder text whose foreground color names the
    image. Every other terminal gets the prepared half blocks.
    """
    if mode!="auto":return None,"Derived terminal cells"
    environ=os.environ if environ is None else environ
    stream=sys.__stdout__ if stream is None else stream
    source=sys.__stdin__ if source is None else source
    try:
        from rich.text import Text
        from textual.widgets import Static
        blocks=Static(HalfBlocks(),id="brand-graphic"),"Prepared half blocks, original raster"
    except Exception as exc:
        # A missing optional dependency or unreadable asset must not prevent startup.
        return None,"Derived terminal cells ("+type(exc).__name__+")"
    # The image id travels as a 24-bit foreground color; a narrower palette would change it.
    # A multiplexer may show the unanswered query as a title, so it is not asked.
    if (environ.get("COLORTERM") not in ("truecolor","24bit") or "TMUX" in environ or "STY" in environ
            or stream is None or source is None or not stream.isatty()):
        return blocks
    try:
        if not placeholders_supported(stream,source,"kitty" in environ.get("TERM","")):
            return blocks
        image=secrets.randbelow(0xfffffe)+1
        data=base64.b64encode(ASSETS.joinpath("original-logo-terminal.png").read_bytes()).decode("ascii")
        # Only the first chunk may carry keys other than m and q.
        keys=f"f=100,i={image},q=2,"
        for start in range(0,len(data),4096):
            more=int(start+4096<len(data))
            stream.write(f"\x1b_G{keys}m={more};{data[start:start+4096]}\x1b\\");keys="q=2,"
        stream.write(f"\x1b_Ga=p,U=1,i={image},c={GRAPHIC_COLUMNS},r={GRAPHIC_ROWS},q=2\x1b\\")
        stream.flush()
        atexit.register(release_graphic,stream,image)
    except Exception:
        # A terminal that cannot be asked or closes mid-way keeps the half blocks.
        return blocks
    rows="\n".join("".join("\U0010eeee"+chr(DIACRITICS[row])+chr(DIACRITICS[column])
                           for column in range(GRAPHIC_COLUMNS)) for row in range(GRAPHIC_ROWS))
    color=f"rgb({image>>16},{image>>8&255},{image&255})"
    return Static(Text(rows,style=color,no_wrap=True),id="brand-graphic"),"Kitty graphics protocol, original raster"

def release_graphic(stream,image):
    """Delete the placement and free the image data in the terminal."""
    try:
        stream.write(f"\x1b_Ga=d,d=I,i={image},q=2\x1b\\");stream.flush()
    except (OSError,ValueError):
        pass
