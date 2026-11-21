import subprocess
import sys

# Separate executables: legacy and canonical PSIO never share one image.
outputs = []
for executable in sys.argv[1:]:
    result = subprocess.run([executable], capture_output=True, text=True, timeout=30)
    if result.returncode:
        raise SystemExit(f"{executable} failed: {result.returncode}\n{result.stdout}{result.stderr}")
    outputs.append(result.stdout)
if outputs[0] != outputs[1]:
    raise SystemExit("Actual SDK name JSON/key/frac32 output differs between independent implementations")
print(f"Actual SDK name parity passed: {len(outputs[0].splitlines())} rows")
