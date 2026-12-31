"""Pinned pip. Accept only distribution names with optional exact versions."""
import contextlib
import io
import os
import re
import sys
import zipfile


def run(wheel, target, command):
    args = command.split()
    if args != ["list"] and not (len(args)>1 and args[0]=="install" and
            all(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._-]*(?:==[a-zA-Z0-9][a-zA-Z0-9.+_-]*)?",x)
                for x in args[1:])):
        raise ValueError("pip list | pip install package[==version] ...")
    os.makedirs(target, exist_ok=True)
    lib = wheel + ".lib"
    if not os.path.isfile(os.path.join(lib,".ok")):
        with zipfile.ZipFile(wheel) as z:
            z.extractall(lib)
        open(os.path.join(lib,".ok"),"w").close()
    sys.path.insert(0,lib)
    out = io.StringIO()
    try:
        from pip._internal.cli.main import main
        options=["--isolated","--disable-pip-version-check","--no-input","--no-cache-dir"]
        if args[0]=="install":
            options+=["install","--only-binary=:all:","--platform=any","--abi=none",
                      "--implementation=py","--use-deprecated=legacy-certs","--no-compile",
                      "--progress-bar=off","--upgrade","--target",target,*args[1:]]
        else:
            options+=["list","--path",target]
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            rc=main(options)
        return ("pip • "+str(rc)+"\n"+out.getvalue())
    finally:
        sys.path.remove(lib)
