"""Quick check that the e2e plumbing works: start driver, open a PDF, read state, close."""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
import harness as H  # noqa: E402

t0 = time.time()
print("exe:", H.exe_path(), flush=True)
d = H.Driver()
d.start()
print("driver pid", d.proc.pid, "alive", d.proc.poll() is None, flush=True)
try:
    a = H.App([os.path.join(H.FIX, "text.pdf")])
    print("session up in %.1fs" % (time.time() - t0), flush=True)
    a.wait_doc()
    print("doc", a.doc_id(), "pages", a.tab("t.count"), flush=True)
    print("tiles", len(a.d.find_elements("css selector", "img.tile")), flush=True)
    print("security", a.invoke("security_status"), flush=True)
    a.screenshot("smoke.png")
    a.close()
finally:
    d.stop()
print("done in %.1fs" % (time.time() - t0))
