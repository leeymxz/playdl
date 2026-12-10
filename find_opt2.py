import sys
import re

sys.stdout.reconfigure(encoding="utf-8")
text = open(
    r"C:\Users\Administrator\Documents\Loomy Workspace\my-downloader\crates\hydra-gui\src\app.rs",
    encoding="utf-8",
).read()

# 找 on_opt_field 的调用处（谁把 OptField 包成 Message）
for m in re.finditer(r"on_opt_field\(", text):
    s = max(0, m.start() - 60)
    print(f"L{text[:m.start()].count(chr(10))+1}: ...{text[s:m.start()+30].replace(chr(10),' ')}...")
print("---")
# Message 里可能有的 OptField 相关变体
for m in re.finditer(r"(Opt[A-Z]\w+\(OptField\)|OptFieldChanged|OptSetting|OptField\()", text):
    print(f"L{text[:m.start()].count(chr(10))+1}: {m.group(0)}")