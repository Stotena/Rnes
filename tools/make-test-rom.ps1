# Builds a small NROM test cartridge for Rnes: colourful tile grid, no input.
$ErrorActionPreference = 'Stop'

$prg = New-Object byte[] 16384
for ($i = 0; $i -lt $prg.Length; $i++) { $prg[$i] = 0xEA }

$code = [byte[]]@(
    0x78,                   # SEI
    0xD8,                   # CLD
    0xA2,0xFF,              # LDX #$FF
    0x9A,                   # TXS
    0x2C,0x02,0x20,         # wait1: BIT $2002
    0x10,0xFB,              # BPL wait1
    0x2C,0x02,0x20,         # wait2: BIT $2002
    0x10,0xFB,              # BPL wait2
    0xA9,0x00,              # LDA #0
    0x8D,0x00,0x20,         # STA $2000
    0x8D,0x01,0x20,         # STA $2001
    0xA9,0x3F,              # LDA #$3F
    0x8D,0x06,0x20,         # STA $2006
    0xA9,0x00,              # LDA #0
    0x8D,0x06,0x20,         # STA $2006
    0xA2,0x00,              # LDX #0
    0xBD,0x00,0x90,         # pal_loop: LDA $9000,X
    0x8D,0x07,0x20,         # STA $2007
    0xE8,                   # INX
    0xE0,0x20,              # CPX #$20
    0xD0,0xF5,              # BNE pal_loop
    0xA9,0x20,              # LDA #$20
    0x8D,0x06,0x20,         # STA $2006
    0xA9,0x00,              # LDA #0
    0x8D,0x06,0x20,         # STA $2006
    0xA2,0x00,              # LDX #0
    0xA0,0x04,              # LDY #4
    0x8A,                   # fill: TXA
    0x8D,0x07,0x20,         # STA $2007
    0xE8,                   # INX
    0xD0,0xF9,              # BNE fill (256 bytes)
    0x88,                   # DEY
    0xD0,0xF6,              # BNE fill (4 pages)
    0xA9,0x00,              # LDA #0
    0x8D,0x05,0x20,         # STA $2005
    0x8D,0x05,0x20,         # STA $2005
    0xA9,0x08,              # LDA #$08
    0x8D,0x00,0x20,         # STA $2000
    0xA9,0x0A,              # LDA #$0A
    0x8D,0x01,0x20,         # STA $2001
    0x4C,0x58,0x80,         # loop: JMP loop
    0x40,                   # NMI: RTI
    0x40                    # IRQ: RTI
)
[Array]::Copy($code, 0, $prg, 0, $code.Length)

$palette = [byte[]]@(
    0x0F,0x01,0x11,0x21,
    0x0F,0x06,0x16,0x26,
    0x0F,0x09,0x19,0x29,
    0x0F,0x0C,0x1C,0x2C,
    0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0
)
[Array]::Copy($palette, 0, $prg, 0x1000, $palette.Length)

# NMI, RESET and IRQ vectors.
$prg[0x3FFA] = 0x5B; $prg[0x3FFB] = 0x80
$prg[0x3FFC] = 0x00; $prg[0x3FFD] = 0x80
$prg[0x3FFE] = 0x5C; $prg[0x3FFF] = 0x80

$chr = New-Object byte[] 8192
for ($tile = 0; $tile -lt 256; $tile++) {
    $base = $tile * 16
    for ($row = 0; $row -lt 8; $row++) {
        $a = (($tile * 7 + $row * 5) % 16)
        $b = (($tile * 3 + $row * 9) % 16)
        $chr[$base + $row] = [byte](($a -shl 4) -bor $a)
        $chr[$base + 8 + $row] = [byte](($b -shl 4) -bor $b)
    }
}

$header = [byte[]]@(0x4E,0x45,0x53,0x1A, 1, 1, 0, 0, 0,0,0,0, 0,0,0,0)
$rom = New-Object byte[] ($header.Length + $prg.Length + $chr.Length)
[Array]::Copy($header, 0, $rom, 0, $header.Length)
[Array]::Copy($prg, 0, $rom, $header.Length, $prg.Length)
[Array]::Copy($chr, 0, $rom, $header.Length + $prg.Length, $chr.Length)

$out = Join-Path $PSScriptRoot 'test-grid.nes'
[IO.File]::WriteAllBytes($out, $rom)
Write-Output "Wrote $out ($($rom.Length) bytes)"
