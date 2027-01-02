# `open_cmd` examples

- [Highlighters](#highlighters)
- [Archives](#archives)
- [Compressed files](#compressed-files)
- [Documents](#documents)
- [Data](#data)
- [Certificates](#certificates)
- [Media](#media)
- [Programs](#programs)
- [Credit](#credit)

Copy the [`open_cmd`](configuration.md#open_cmd) lines you want into
`vedi.conf`. Each needs its command installed.
[By file type](configuration.md#by-file-type) says what `--no-raw`,
`--no-fallback` and the order of the lines do.

## Highlighters

    open_cmd --highlight bat --color=always --paging=never --style=plain --file-name %s -
    open_cmd --highlight chroma -f terminal256 --filename %s
    open_cmd --highlight highlight -O xterm256 --force --syntax-by-name %s
    open_cmd --highlight sh -c 'pygmentize -f terminal256 -P stripnl=False -l "$(pygmentize -N "$1")"' sh %s

Each line is a [fallback](configuration.md#by-file-type) that
[only colors](configuration.md#colors-only) the file, with
[bat](https://github.com/sharkdp/bat),
[chroma](https://github.com/alecthomas/chroma),
[highlight](https://gitlab.com/saalen/highlight) or
[Pygments](https://pygments.org). Use one of them.

- `--style=plain` has bat print the file's text and nothing else. vedi numbers
  the lines itself, with `#`.
- `stripnl=False` keeps Pygments from dropping a file's leading blank lines,
  which would put every line out of place.

## Archives

    open_cmd --no-raw --no-fallback *.{tar,tar.*,tgz} tar -tvf %s
    open_cmd --no-raw --no-fallback *.{zip,jar,whl,7z,iso,cpio} bsdtar -tvf %s

Each line lists the archive's files. bsdtar is part of libarchive.

## Compressed files

    open_cmd --no-raw --no-fallback *.{gz,bz2,xz,zst} bsdcat

bsdcat, also part of libarchive, reads all four. To color the text with bat,
which takes the file's type from its name without the last extension:

    open_cmd --no-raw --no-fallback *.{gz,bz2,xz,zst} bash -o pipefail -c 'bsdcat "$1" | bat --color=always --paging=never --style=plain --file-name "${1%.*}"' bash %s

Put either line below the tar line so `a.tar.gz` opens as a listing. `O` then
runs the decompressor on the archive.

## Documents

    open_cmd --no-raw --no-fallback *.pdf pdftotext -layout %s -
    open_cmd --no-raw --no-fallback *.{docx,odt,epub} pandoc -t plain %s
    open_cmd *.{html,htm} w3m -dump -T text/html
    open_cmd *.md mdcat --ansi

pdftotext is part of poppler. `O` shows the source of an HTML or Markdown file.

## Data

    open_cmd *.csv column -s, -t
    open_cmd --no-fallback *.json jq -C .
    open_cmd --no-fallback *.{jsonl,ndjson} jq -C -c .
    open_cmd *.xml bash -o pipefail -c 'xmllint --format - | bat --color=always --paging=never -l xml'
    open_cmd --no-raw --no-fallback *.{db,sqlite,sqlite3} sqlite3 -readonly %s .schema

- column lines the fields up, so `P` can [pin](usage.md#pinned-lines) the
  header and `c` can select one [column](usage.md#blocks).
- column splits a quoted field at each comma in it.
- The sqlite3 line shows the database's tables, not their rows.

## Certificates

    open_cmd --no-raw --no-fallback *.{crt,cer} openssl x509 -text -noout
    open_cmd --no-raw --no-fallback *.csr openssl req -text -noout

openssl reads a certificate as PEM or DER, and a request as PEM only. To copy
the PEM text, open the file with `--no-open-cmd`.

## Media

    open_cmd --no-raw --no-fallback *.{mp3,flac,mp4,mkv,mov,webm} ffprobe -v error -show_format -show_streams %s
    open_cmd --no-raw --no-fallback *.{png,jpg,jpeg,gif,webp,heic} exiftool %s

Each line shows what the file says about itself, such as its length and size.

## Programs

    open_cmd --no-raw --no-fallback *.{o,a} nm -C %s
    open_cmd --no-raw --no-fallback *.so nm -DC %s
    open_cmd --no-raw --no-fallback *.{bin,dat} xxd

nm lists the symbols, with `-D` those a stripped library still exports. xxd
shows the bytes in hex.

## Credit

Many of these file types and commands are from
[lesspipe](https://github.com/wofr06/lesspipe)'s list of the files it reads.
