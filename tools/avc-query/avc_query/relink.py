"""Write a version-bumped copy of a composition with its media relinked to HAP.

The original .avc is never modified. A file path is stored in FOUR places per clip, not
one, so relinking by rewriting <VideoFormatReaderSource fileName> alone would leave
Resolume preloading the original CPU-decoded file:

    <PreloadData><VideoFile value="D:\\...mov"/></PreloadData>
    <VideoSource ...><VideoFormatReaderSource fileName="D:\\...mov"/></VideoSource>
    <PreloadData><AudioFile value="D:\\...mov"/></PreloadData>
    <AudioFileSource FileName="D:\\...mov"/>

so the rewrite replaces the path string wherever it appears. That is safe because a full
absolute path is unique enough not to collide with anything else in the document, and it
keeps the rest of the file byte-identical — no XML round-trip, no reordered attributes.
"""

from __future__ import annotations

import os
import re
import tempfile
from dataclasses import dataclass
from pathlib import Path
from xml.sax.saxutils import escape

from .media import ConvertOpts, Media, output_path
from .parse import safe_fromstring
from .paths import to_win

_ATTR_QUOTES = {'"': "&quot;", "'": "&apos;"}
_DOUBLE_QUOTE = {'"': "&quot;"}


def xml_attr_escape(val: str) -> str:
    """Escape `&`, `<`, `>`, `\"`, and `'` for safe inclusion inside any XML attribute."""
    return escape(val, _ATTR_QUOTES)


def atomic_write_verified_xml(
    target: Path, xml_bytes: bytes, *, allow_overwrite: bool = False
) -> None:
    """Verify XML is well-formed (and DTD/entity-free) before atomic temp+replace write."""
    safe_fromstring(xml_bytes)
    target.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_str = tempfile.mkstemp(
        dir=target.parent, prefix=f".{target.name}.", suffix=".tmp"
    )
    tmp_path = Path(tmp_str)
    try:
        with os.fdopen(fd, "wb") as fh:
            fh.write(xml_bytes)
            fh.flush()
            os.fsync(fh.fileno())
        if not allow_overwrite and target.exists():
            raise RuntimeError(f"refusing to overwrite {target}")
        os.replace(tmp_path, target)
    except BaseException:
        tmp_path.unlink(missing_ok=True)
        raise

# vX.Y or vX.Y.Z anywhere in the name: 'glitch dynamics v3.1.0 cv control'.
_VERSION = re.compile(r"v(\d+)\.(\d+)(?:\.(\d+))?", re.IGNORECASE)


@dataclass
class RelinkPlan:
    source_avc: Path
    target_avc: Path
    old_stem: str
    new_stem: str
    mapping: dict                      # {old windows path: new windows path}
    needs_conversion: list             # Media still to encode
    unresolvable: list                 # Media that cannot be converted (missing/unreadable)


def bump_version(stem: str) -> str:
    """Bump the patch field. 'x v3.1.0 y' -> 'x v3.1.1 y'; 'x v1.0' -> 'x v1.0.1'.

    A two-field version is read as though its patch were 0. A name with no version at all
    is treated as an implicit v1.0.0, so it gains ' v1.0.1'.
    """
    matches = list(_VERSION.finditer(stem))
    if not matches:
        return f"{stem} v1.0.1"
    m = matches[-1]
    major, minor = int(m.group(1)), int(m.group(2))
    patch = int(m.group(3) or 0) + 1
    return f"{stem[:m.start()]}v{major}.{minor}.{patch}{stem[m.end():]}"


def next_free(directory: Path, stem: str) -> str:
    """Keep bumping until the name is free, so an existing version is never overwritten."""
    candidate = bump_version(stem)
    while (directory / f"{candidate}.avc").exists():
        candidate = bump_version(candidate)
    return candidate


def plan(source_avc: Path, media: list[Media], opts: ConvertOpts) -> RelinkPlan:
    mapping: dict = {}
    needs: list[Media] = []
    unresolvable: list[Media] = []

    for m in media:
        if m.verdict == "optimal":
            continue  # already a GPU codec — leave the link alone
        if m.verdict in ("missing", "unreadable"):
            unresolvable.append(m)
            continue
        out = output_path(m, opts)
        if os.path.isfile(out):
            mapping[m.file_path] = to_win(out)
        else:
            needs.append(m)

    old_stem = source_avc.stem
    new_stem = next_free(source_avc.parent, old_stem)
    return RelinkPlan(
        source_avc=source_avc,
        target_avc=source_avc.parent / f"{new_stem}.avc",
        old_stem=old_stem,
        new_stem=new_stem,
        mapping=mapping,
        needs_conversion=needs,
        unresolvable=unresolvable,
    )


def rewrite(text: str, mapping: dict, old_stem: str, new_stem: str) -> tuple[str, int]:
    """Swap every stored path and retitle the composition. Returns (text, replacements).

    Replacement runs in a single pass with longest keys first so one replacement's
    output is never re-matched by another mapping entry, and quotes are XML-escaped.
    """
    lookup: dict[str, str] = {}
    for old, new in mapping.items():
        if not old:
            continue
        new_esc = xml_attr_escape(new)
        # Match both standard double-quoted attribute escaping (`"` -> `&quot;`, literal `'`)
        # and full `&apos;` escaping if present in the source XML.
        lookup[escape(old, _DOUBLE_QUOTE)] = new_esc
        lookup[xml_attr_escape(old)] = new_esc

    count = 0
    if lookup:
        ordered_keys = sorted(lookup, key=len, reverse=True)
        pattern = re.compile("|".join(re.escape(k) for k in ordered_keys))
        text, count = pattern.subn(lambda m: lookup[m.group(0)], text)

    # Resolume shows the name stored inside the file, not the filename, so retitle both
    # places it lives — otherwise the copy opens still calling itself the old version.
    if old_stem != new_stem:
        old_variants = sorted(
            {escape(old_stem, _DOUBLE_QUOTE), xml_attr_escape(old_stem)},
            key=len,
            reverse=True,
        )
        old_alt = "|".join(re.escape(v) for v in old_variants)
        new_esc = xml_attr_escape(new_stem)
        text = re.sub(
            r'(<CompositionInfo\b[^>]*?\bname=")(?:' + old_alt + r')(")',
            lambda m: m.group(1) + new_esc + m.group(2),
            text,
            count=1,
        )
        text = re.sub(
            r'(<Param\b[^>]*?\bname="Name"[^>]*?\bvalue=")(?:' + old_alt + r')(")',
            lambda m: m.group(1) + new_esc + m.group(2),
            text,
            count=1,
        )
    return text, count


def apply(p: RelinkPlan) -> int:
    """Binary I/O throughout, verified well-formed XML, written atomically.

    Text mode would translate the file's CRLF line endings to LF on read and write them
    back as LF, silently rewriting all ~8.7k lines of a composition that is supposed to
    change only where a path does.
    """
    raw = p.source_avc.read_bytes()
    text, count = rewrite(raw.decode("utf-8"), p.mapping, p.old_stem, p.new_stem)
    atomic_write_verified_xml(p.target_avc, text.encode("utf-8"), allow_overwrite=False)
    return count
