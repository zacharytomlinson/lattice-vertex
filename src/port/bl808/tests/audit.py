#!/usr/bin/env python3
"""Check linked context ABI and detached-flash placement; does not execute silicon."""
from pathlib import Path
import re
import subprocess
import sys

elf, objdump = sys.argv[1:]
symbols, sizes = {}, {}
for line in subprocess.check_output(["nm", "-n", "-S", elf], text=True).splitlines():
    words = line.split()
    if len(words) in (3, 4):
        symbols[words[-1]] = int(words[0], 16)
        if len(words) == 4:
            sizes[words[-1]] = int(words[1], 16)
assert not subprocess.check_output(["nm", "-u", elf], text=True).strip()
assert symbols["lattice_bl808_trap"] % 64 == 0
assert symbols["__ebss"] <= symbols["__boot_stack_bottom"] == 0x2202f000
assert symbols["__boot_stack_top"] == 0x22030000
assert symbols["capture_entry"] % 64 == 0
assert symbols["__ebss"] <= symbols["__capture"] == 0x2202e000
assert symbols["__capture_end"] - symbols["__capture"] == 528
assert symbols["__capture_end"] <= symbols["__boot_stack_bottom"]
lo, hi = symbols["__flash_ram"], symbols["__flash_ram_end"]
assert lo == symbols["bl808_flash_trap"] == 0x22038000 and lo < hi <= 0x22039000
assert hi-lo > 128, "flash transaction was not linked"
assembly = subprocess.check_output([objdump, "-d", "--no-show-raw-insn", "--no-print-imm-hex", elf], text=True)
assert "<unknown>" not in assembly


def body(name):
    start = symbols[name]
    lines = []
    for line in assembly.splitlines():
        match = re.match(r"\s*([0-9a-f]+):", line)
        if match and start <= int(match[1], 16) < start + sizes.get(name, 4096):
            lines.append(line)
            if name not in sizes and re.search(r"\bret\s*$", line):
                break
    assert lines, name
    return "\n".join(lines)


save, restore = body("lattice_bl808_trap"), body("lattice_bl808_restore")
setup = body("lattice_bl808_configure_stack")
assert re.search(r"\blui\s+t0,\s*48\b", setup)
assert re.search(r"\bcsrc\s+2017,\s*t0\b", setup)  # MEXSTATUS, only bits 16/17.
assert re.search(r"\bcsrr\s+a0,\s*2017\b", setup)
assert re.search(r"\band\s+a0,\s*a0,\s*t0\b", setup)
fetch = body("lattice_bl808_configure_fetch")
assert re.search(r"\bcsrsi\s+1985,\s*1\b", fetch)  # MHCR.IE only; data cache unchanged.
assert len(re.findall(r"\bfence\.i\b", fetch)) == 2
assert re.search(r"\bcsrr\s+a0,\s*1985\b", fetch)
assert re.search(r"\bandi\s+a0,\s*a0,\s*1\b", fetch)
# Every architectural integer register except SP has its own frame slot.
names = "ra sp gp tp t0 t1 t2 s0 s1 a0 a1 a2 a3 a4 a5 a6 a7 s2 s3 s4 s5 s6 s7 s8 s9 s10 s11 t3 t4 t5 t6".split()
for slot, name in enumerate(names):
    if name == "sp":
        continue
    for text, opcode in [(save, "sw"), (restore, "lw")]:
        assert re.search(rf"\b{opcode}\s+{name},\s*{slot*4}\(sp\)", text), (opcode, name)
assert re.search(r"addi\s+sp,\s*sp,\s*-288", save)
assert re.search(r"addi\s+sp,\s*sp,\s*288", restore)
for name, text, opcode in [("bl808_fp_save", save, "fsw"), ("bl808_fp_restore", restore, "flw")]:
    assert name in text
    fp = body(name)
    assert len(re.findall(rf"\b{opcode}\b", fp)) == 32
assert "mret" in restore
capture = body("capture_entry")
for slot, name in enumerate(["t0", "t1", "t2"]):
    for opcode in ["sw", "lw"]:
        assert re.search(rf"\b{opcode}\s+{name},\s*{slot*4}\(sp\)", capture)
assert "lattice_bl808_trap" in capture
assert not re.search(r"\b(call|jalr)\b", capture)
# The detached flash path may only branch inside SRAM and return to its caller
# after restoring XIP. No relocated helper may call an XIP function.
detached = subprocess.check_output([objdump, "-d", "-j", ".flash_ram", "--no-show-raw-insn", elf], text=True)
for opcode, operands in re.findall(r"^\s*[0-9a-f]+:\s+(\S+)\s*(.*)$", detached, re.M):
    assert opcode not in {"auipc", "call", "tail", "jal", "jalr", "jr"}, (opcode, operands)
    if opcode.startswith("b") or opcode == "j":
        address = int(re.search(r"\b0x([0-9a-f]+) <", operands)[1], 16)
        assert lo <= address < hi, (opcode, operands)
print(f"ELF audit: full GPR/FP frame; CLIC alignment; OCRAM {symbols['__ebss']-0x22020000} bytes + 4096 boot stack; flash SRAM {hi-lo} bytes")
