#!/usr/bin/env python3
"""Makes a project of a family that never lived, to try pramen, to show it and to take pictures of it.

    python3 examples/novak/make.py FOLDER        # needs `pramen` on the PATH and Pillow

The registers and portraits are drawn by these scripts. Lhota and Kunov do not exist; the cities do.
"""

import json
import os
import random
import subprocess
import sys
import tempfile
from functools import cache
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

from portraits import album

random.seed(1851)

# name, sex, born, died, where born, work; the key is the ref in the batch
PEOPLE = {
    "emma": ("Emma Novak", "female", "1915-05-02", "1998", "rapids", "teacher"),
    "josef": ("Josef Novák", "male", "1884-03-14", "1951-11-08", "lhota", "carpenter"),
    "marie": ("Marie Horáková", "female", "1889-09-27", "1962-02-19", "vienna", "seamstress"),
    "vaclav": ("Václav Novák", "male", "1851-03-19", "1919-01-30", "lhota", "smith"),
    "anna": ("Anna Dvořáková", "female", "1856-07-22", "1931-04-11", "kunov", ""),
    "karel": ("Karel Horák", "male", "1859-10-30", "1924-06-02", "lhota", "bricklayer"),
    "barbora": ("Barbora Malá", "female", "1863-12-01", "1940-08-15", "kunov", "cook"),
    "matej": ("Matěj Novák", "male", "1818-02-20", "1887-12-12", "lhota", "smith"),
    "rozalie": ("Rozálie Černá", "female", "1824-08-30", "1899-03-03", "kunov", ""),
    "jiri": ("Jiří Dvořák", "male", "1822-04-23", "1890-10-17", "kunov", "weaver"),
    "eva": ("Eva Veselá", "female", "1830-12-24", "1901-05-29", "kunov", ""),
    "frantisek": ("František Horák", "male", "1827-10-03", "1896-07-07", "lhota", "miller"),
    "ludmila": ("Ludmila Zelená", "female", "1833-09-15", "1905-01-21", "lhota", ""),
    "tomas": ("Tomáš Novák", "male", "1787-12-20", "1849-02-14", "lhota", "smith"),
    "dorota": ("Dorota Svobodná", "female", "1793-02-05", "1860-11-26", "kunov", ""),
    "simon": ("Šimon Černý", "male", "1795-10-27", "1866-07-09", "kunov", "shepherd"),
    "jakub": ("Jakub Novák", "male", "1752-07-24", "1813-09-18", "lhota", "smith"),
    "magdalena": ("Magdaléna Králová", "female", "1760-07-21", "1829-04-02", "lhota", ""),
    "frank": ("Frank Novak", "male", "1911-08-12", "1979", "rapids", "printer"),
    "antonin": ("Antonín Novák", "male", "1887-06-12", "1916-07-04", "lhota", "smith"),
}
# Their baptisms are still to be found.
UNPROVEN = {"barbora", "simon", "magdalena"}
# child: father, mother
PARENTS = {
    "emma": ("josef", "marie"),
    "frank": ("josef", "marie"),
    "josef": ("vaclav", "anna"),
    "antonin": ("vaclav", "anna"),
    "marie": ("karel", "barbora"),
    "vaclav": ("matej", "rozalie"),
    "anna": ("jiri", "eva"),
    "karel": ("frantisek", "ludmila"),
    "matej": ("tomas", "dorota"),
    "rozalie": ("simon", None),
    "tomas": ("jakub", "magdalena"),
}
MARRIED = {
    ("josef", "marie"): ("1910-06-11", "rapids"),
    ("vaclav", "anna"): ("1880-11-16", "kunov"),
    ("karel", "barbora"): ("1886-02-09", "vienna"),
    ("matej", "rozalie"): ("1846-05-05", "lhota"),
    ("jiri", "eva"): ("1853-02-01", "kunov"),
    ("frantisek", "ludmila"): ("1855-11-13", "lhota"),
    ("tomas", "dorota"): ("1814-01-25", "lhota"),
    ("jakub", "magdalena"): ("1783-02-11", "lhota"),
}
PLACES = {
    "lhota": ("Lhota", "village", [49.602, 15.581]),
    "kunov": ("Kunov", "village", [49.655, 15.702]),
    "vienna": ("Vienna", "city", [48.208, 16.373]),
    "hamburg": ("Hamburg", "city", [53.546, 9.966]),
    "rapids": ("Cedar Rapids", "city", [41.977, -91.666]),
}
LATIN = {
    "Josef": "Josephus", "Marie": "Maria", "Václav": "Wenceslaus", "Anna": "Anna", "Karel": "Carolus",
    "Barbora": "Barbara", "Matěj": "Mathias", "Rozálie": "Rosalia", "Jiří": "Georgius", "Eva": "Eva",
    "František": "Franciscus", "Ludmila": "Ludmilla", "Tomáš": "Thomas", "Dorota": "Dorothea",
    "Šimon": "Simon", "Jakub": "Jacobus", "Magdaléna": "Magdalena", "Antonín": "Antonius",
}
GERMAN = {
    "Novák": "Nowak", "Horák": "Horzak", "Horáková": "Horzak", "Dvořák": "Dworzak", "Dvořáková": "Dworzak",
    "Malá": "Mala", "Černá": "Czerny", "Černý": "Czerny", "Veselá": "Wesely", "Zelená": "Zeleny",
    "Svobodná": "Swoboda", "Králová": "Kral",
}
WORK = {
    "smith": "faber ferrarius", "weaver": "textor", "miller": "molitor", "shepherd": "opilio",
    "bricklayer": "murarius", "carpenter": "faber lignarius", "": "inquilinus",
}
MONTHS = "Jan. Febr. Mart. Apr. Maji Junii Julii Aug. 7bris 8bris 9bris Xbris".split()
GODPARENTS = [
    ("Petrus Dworzak", "molitor"), ("Catharina Kral", "uxor fabri"), ("Joannes Swoboda", "rusticus"),
    ("Theresia Zeleny", "vidua"), ("Martinus Wesely", "textor"), ("Veronica Czerny", "virgo"),
]
FONTS = [
    "/usr/share/fonts/type1/gsfonts/z003034l.pfb",
    "/usr/share/fonts/opentype/urw-base35/Z003-MediumItalic.otf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf",
]


@cache
def font(size):
    path = next((f for f in FONTS if os.path.exists(f)), None)
    return ImageFont.truetype(path, size) if path else ImageFont.load_default(size)


def latin(person):
    given, surname = PEOPLE[person][0].split(" ", 1)
    return f"{LATIN.get(given, given)} {GERMAN.get(surname, surname)}"


def baptism(child):
    """What the priest wrote: the parts of an entry, and the godparents."""
    day = PEOPLE[child][2]
    year, month, date = day.split("-")
    father, mother = PARENTS.get(child, (None, None))
    godparents = random.sample(GODPARENTS, 2)
    lines = [f"Die {int(date)}. {MONTHS[int(month) - 1]} natus et baptizatus est"]
    if PEOPLE[child][1] == "female":
        lines = [lines[0].replace("natus et baptizatus", "nata et baptizata")]
    lines.append(f"{latin(child).split()[0]}, " + ("filius" if PEOPLE[child][1] == "male" else "filia") + " legit.")
    if father:
        lines.append(f"Pater {latin(father)}, {WORK[PEOPLE[father][5]]} de {PLACES[PEOPLE[father][4]][0]}")
    else:
        surname = latin(child).split()[1]
        lines.append(f"Pater {random.choice(['Laurentius', 'Paulus', 'Adamus'])} {surname}, inquilinus")
    lines.append(f"Mater {latin(mother) if mother else random.choice(['Justina', 'Salomena', 'Apolonia'])}")
    lines.append(f"Patrini {godparents[0][0]}, {godparents[0][1]}, et {godparents[1][0]}, {godparents[1][1]}")
    return year, lines, godparents


def filler():
    given = {sex: sorted({LATIN[p[0].split()[0]] for p in PEOPLE.values() if p[1] == sex and p[0].split()[0] in LATIN}) for sex in ("male", "female")}
    girl = random.random() < 0.5
    child = random.choice(given["female" if girl else "male"])
    father, mother = random.choice(given["male"]), random.choice(given["female"])
    one, other = random.sample(GODPARENTS, 2)
    return [
        f"Die {random.randint(1, 28)}. ejusdem {'baptizata' if girl else 'baptizatus'} est",
        f"{child}, {'filia' if girl else 'filius'} legit.",
        f"Pater {father} {random.choice(list(GERMAN.values()))}, {random.choice(list(WORK.values()))} de Lhota",
        f"Mater {mother}",
        f"Patrini {one[0]} et {other[0]}",
    ]


def page(path, year, number, entry, row):
    """Draws one page of a register with `entry` as the `row`th of four."""
    w, h = 1500, 2100
    paper = Image.new("RGB", (w, h), (229, 213, 180))
    spots = Image.effect_noise((w // 6, h // 6), 38).filter(ImageFilter.GaussianBlur(1.5)).resize((w, h))
    paper = Image.blend(paper, Image.merge("RGB", [spots.point(lambda v, k=k: int(v * k)) for k in (1.5, 1.36, 1.1)]), 0.24)
    draw = ImageDraw.Draw(paper)
    ink, faint = (62, 40, 24), (150, 112, 78)
    draw.text((w // 2, 95), f"Liber Baptizatorum  Anno {year}", font=font(62), fill=ink, anchor="mm")
    draw.text((w - 110, 95), str(number), font=font(50), fill=ink, anchor="mm")
    for y in (160, 168):
        draw.line((70, y, w - 70, y), fill=faint, width=2)
    draw.line((330, 168, 330, h - 90), fill=faint, width=2)
    for k in range(4):
        top = 200 + k * 460
        lines = entry if k == row else filler()
        draw.text((90, top + 26), lines[1].split(",")[0], font=font(48), fill=ink)
        for n, line in enumerate(lines):
            x, y = 365 + random.randint(-4, 8), top + 16 + n * 78
            size = 52
            while draw.textlength(line, font=font(size)) > w - x - 90:
                size -= 1
            draw.text((x, y + random.randint(-3, 3)), line, font=font(size), fill=ink)
        draw.line((70, top + 430, w - 70, top + 430), fill=faint, width=1)
    shade = Image.linear_gradient("L").rotate(90).resize((w, h)).point(lambda v: 255 - max(0, 60 - v))
    paper = Image.composite(paper, Image.new("RGB", (w, h), (120, 92, 60)), shade)
    paper = paper.rotate(random.uniform(-0.5, 0.5), resample=Image.BILINEAR, fillcolor=(196, 176, 140))
    path.parent.mkdir(parents=True, exist_ok=True)
    paper.filter(ImageFilter.GaussianBlur(0.7)).save(path, quality=84)
    return f"0.03,{(200 + row * 460 - 14) / h:.3f},0.94,{452 / h:.3f}"


def batch(folder, pictures):
    ops = []

    def create(entity, ref=None, /, **data):
        ops.append({"op": "create", "kind": entity, **({"ref": "$" + ref} if ref else {}), "data": data})

    def claim(person, kind, /, **data):
        create("claim", person="$" + person, kind=kind, **data)

    for ref, (name, kind, at) in PLACES.items():
        create("place", ref, name=name, kind=kind, at=at)
    create("source", "old", title="Baptisms, Lhota 1750-1800", call_number="Lhota 1", repository="Regional archive", scans=60,
           anchors=[{"page": "3", "scan": 5}])
    create("source", "new", title="Baptisms, Lhota 1801-1890", call_number="Lhota 4", repository="Regional archive", scans=140,
           anchors=[{"page": "12", "scan": 14}])
    create("source", "ship", title="Passenger lists, Hamburg 1907", call_number="373-7 I", repository="State archive Hamburg")
    create("source", "census", title="Census, Cedar Rapids 1920", repository="National archives")
    create("source", "talk", title="What Emma told her niece in 1994", quality="oral")
    for ref, (name, sex, *_) in PEOPLE.items():
        german = " ".join(GERMAN.get(part, part) for part in name.split())
        create("person", ref, name=name, sex=sex, living=False, variants=[german] if german != name else [])

    last = {"old": 4, "new": 13}
    for ref, (name, sex, born, died, home, work) in sorted(PEOPLE.items(), key=lambda p: p[1][2]):
        year, lines, godparents = baptism(ref)
        cites = []
        if home in ("lhota", "kunov") and ref not in UNPROVEN:
            book = "old" if int(year) <= 1800 else "new"
            last[book] += random.randint(2, 6)
            scan, row = last[book], random.randint(0, 3)
            number = scan - 2
            source = "S1" if book == "old" else "S2"
            region = page(folder / "media/scans" / source / f"{scan:04}.jpg", year, number, lines, row)
            father, mother = PARENTS.get(ref, (None, None))
            named = [{"name": latin(ref).split()[0], "role": "child", "person": "$" + ref}]
            if father:
                named.append({"name": latin(father), "role": "father", "person": "$" + father, "detail": PEOPLE[father][5]})
            if mother:
                named.append({"name": latin(mother), "role": "mother", "person": "$" + mother})
            named += [{"name": n, "role": "godfather" if n.split()[0].endswith("us") or n[0] == "J" else "godmother", "detail": d} for n, d in godparents]
            create("record", "r_" + ref, source="$" + book, kind="birth", title=f"Baptism of {name}", date=born, page=f"p. {number}",
                   parts=[{"scan": scan, "region": region}], language="la", transcription="\n".join(lines), people=named,
                   summary=f"{name} was baptised in Lhota.")
            cites = ["$r_" + ref]
        note = {} if cites else {"note": "From the age in later records."}
        claim(ref, "birth", date=born, place="$" + home, certainty="certain" if cites else "probable", records=cites, **note)
        claim(ref, "death", date=died, place="$rapids" if ref in ("emma", "josef", "marie", "frank") else "$lhota" if ref != "antonin" else None,
              certainty="probable", note="From the family's gravestones.")
        if work:
            claim(ref, "occupation", value=work, date=str(int(year) + 30), certainty="probable", note="Named so when his children were baptised." if sex == "male" else "As the family tells it.")
    for op in ops:
        if op["data"].get("place", 0) is None:
            del op["data"]["place"]

    create("record", "passage", source="$ship", kind="migration", title="Josef Novák sails to New York", date="1907-04-18", language="de",
           transcription="Nowak Josef, 23, Zimmermann, ledig, Lhota, Ziel: Cedar Rapids, Iowa", summary="Josef left Hamburg alone, a carpenter of 23, with an address in Cedar Rapids.",
           people=[{"name": "Nowak Josef", "role": "passenger", "person": "$josef", "detail": "Zimmermann"}])
    create("record", "house", source="$census", kind="census", title="The Novak household in 1920", date="1920-01-09", language="en",
           transcription="Novak Joseph, head, 35, carpenter; Mary, wife, 30; Frank, son, 8; Emma, daughter, 4",
           people=[{"name": "Novak Joseph", "role": "head", "person": "$josef"}, {"name": "Mary", "role": "wife", "person": "$marie"},
                   {"name": "Frank", "role": "son", "person": "$frank"}, {"name": "Emma", "role": "daughter", "person": "$emma"}])
    create("record", "tale", source="$talk", kind="testimony", title="How Emma's parents met", date="1994", language="en",
           transcription="Mother always said they met at a dance in the Czech hall and that he had made the floor himself.",
           people=[{"name": "Emma", "role": "witness", "person": "$emma"}])
    for child, (father, mother) in PARENTS.items():
        for parent in filter(None, (father, mother)):
            doubt = (child, parent) in (("tomas", "jakub"), ("rozalie", "simon"))
            cites = ["$house"] if child in ("emma", "frank") else [] if child == "marie" else ["$r_" + child]
            extra = {"note": "Two men of this name lived in Lhota then; the trade fits only one."} if doubt else {} if cites else {"note": "Marie named them when she married."}
            claim(child, "parent", other="$" + parent, certainty="possible" if doubt else "certain" if cites else "probable", records=cites, **extra)
    for (husband, wife), (date, place) in MARRIED.items():
        claim(husband, "marriage", other="$" + wife, date=date, place="$" + place, certainty="probable", note="From an index; the entry itself is still to be read.")
    claim("josef", "residence", date="1907", place="$hamburg", certainty="certain", records=["$passage"])
    claim("josef", "residence", date="1920", place="$rapids", certainty="certain", records=["$house"])
    claim("marie", "residence", date="1920", place="$rapids", certainty="certain", records=["$house"])
    claim("karel", "residence", date="1886", place="$vienna", certainty="probable", note="Married there, and Marie was born there.")
    claim("vaclav", "residence", date="1884", place="$lhota", house="7", certainty="certain", records=["$r_josef"])
    claim("josef", "event", date="1907-04-18", place="$hamburg", value="sailed to New York", certainty="certain", records=["$passage"])

    create("question", title="Which Jakub Novák was the father of Tomáš?", persons=["$tomas", "$jakub"], **{"for": ["$r_tomas"]},
           text="Lhota had a smith and a cottager of the same name. The baptism calls the father a smith.",
           next=["Burials, Lhota 1800-1820: which of the two died in 1813, and at what number"])
    create("question", title="When did Marie leave Vienna?", persons=["$marie"], text="She married in Cedar Rapids in 1910.",
           next=["Passenger lists of Bremen 1907-1910 under Horak and Horzak"])
    create("question", title="Where did Antonín fall in July 1916?", persons=["$antonin"], next=["Casualty lists of the Austro-Hungarian army, summer 1916"])
    create("lookup", sought="Marie Horáková among the passengers from Hamburg 1907-1910", outcome="not_found", source="$ship", note="Also read as Horak, Horzak and Horschak.")
    create("lookup", sought="other children of Jakub Novák 1783-1800", outcome="inconclusive", source="$old", scans=[[20, 48]])
    create("story", title="Four smiths of Lhota", language="en", people=["$jakub", "$tomas", "$matej", "$vaclav"], text="""\
For more than a century the forge at Lhota number 7 passed from a Novák to a Novák.

## Jakub, the first

Of [Jakub]($jakub) we know little for certain. When his son Tomáš was baptised, the priest called him *faber ferrarius*, a smith [$r_tomas]. There was another Jakub Novák in the village, a cottager, and only the trade tells them apart.

## Tomáš and Matěj

[Tomáš]($tomas) took over the forge as a young man and married Dorota from Kunov. Their son [Matěj]($matej) was baptised in February 1818, with two neighbours as godparents [$r_matej].

## Václav, the last

[Václav]($vaclav) was born in the spring of 1851 [$r_vaclav]. He was still a smith when his own sons came into the world [$r_josef, $r_antonin]. The elder chose wood instead of iron, and an ocean instead of the village. The younger should have had the forge. He fell in July 1916.""")
    create("story", title="A carpenter crosses the ocean", language="en", people=["$josef", "$marie", "$emma"], text="""\
[Josef Novák]($josef) was twenty-three and single when he boarded a ship in Hamburg.

## Hamburg, April 1907

The list calls him *Zimmermann*, a carpenter from Lhota, and already knows where he is going: Cedar Rapids, Iowa [$passage]. Somebody there must have written to him.

## A dance in the Czech hall

[Marie Horáková]($marie) came by another way. Her father was a bricklayer who had left Lhota for Vienna. Their daughter Emma told how they met: at a dance, on a floor that he had made himself [$tale]. Nothing written confirms it, but he was a carpenter, and it is a good story.

## Four at the table

In January 1920 the census found them together: Joseph, Mary, Frank who was eight, and Emma who was four [$house].""")
    for number, (date, place, regions) in enumerate(pictures, start=1):
        people = [{"person": "$" + who, "region": region} for who, region in regions.items()]
        ops.append({"op": "update", "id": f"F{number}", "set": {"date": date, "place": "$" + place, "note": "Drawn for this example.", "people": people}})
    return ops


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)

    def pramen(*args, **kwargs):
        subprocess.run(["pramen", "-C", str(folder), "--actor", "example", *args], check=True, stdout=subprocess.DEVNULL, **kwargs)

    pramen("init", "--title", "Novák of Lhota")
    pictures = []
    with tempfile.TemporaryDirectory() as desk:
        for picture, title, date, place, regions in album(font):
            who = next(iter(regions), "")
            title = title.replace(who + ",", PEOPLE[who][0] + ",") if who else title
            path = Path(desk) / f"{len(pictures)}.jpg"
            picture.save(path, quality=90)
            pramen("add", str(path), "--title", title)
            pictures.append((date, place, regions))
    ops = batch(folder, pictures)
    pramen("apply", "--reason", "A family that never lived", "-", input=json.dumps(ops).encode())
    pramen("root", "P1")
    print(f"look at it with: pramen -C {folder} serve")


if __name__ == "__main__":
    main()
