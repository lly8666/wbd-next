
#!/usr/bin/env bash
# Reuse a frozen native APK body, optionally rebuilding only verified H3046 diagnostic Java.
set -euo pipefail
apk="$(realpath "${1:?frozen apk}")"
manifest="$(realpath "${2:?A1 source manifest}")"
arch="${3:?arm64 or amd64}"
out="$(realpath -m "${4:?output APK}")"
source=a1b26c5d4756eb08c4e94d60cb119ce514f7f142
package=org.wbdnext.rootclient.h3045
label='WBD Root 0.3045'
version=3045
app_source="$source"
diag_repo=""
if [[ $# -eq 5 ]]; then
  diag_repo="$(realpath "$5")"
  app_source="$(git -C "$diag_repo" rev-parse HEAD)"
  test "$app_source" = "${WBD_H3046_APP_SOURCE:?exact H3046 Java source required}"
  git -C "$diag_repo" diff --quiet HEAD -- android/root-app/src/
  test -f "$diag_repo/android/root-app/ci/RootNormalFecBriefTest.java"
  package=org.wbdnext.rootclient.h3046
  label='WBD Root 0.3046 Diagnostic'
  version=3046
fi
case "$arch" in
  arm64) before=37f37798086691d6b2a89320647911a9b5055b8dc4845ff01df2cdebae74f633;;
  amd64) before=37064befea4c250d4dc02975f0dc56db2c48dc43babec61c83574b730dec27ae;;
  *) exit 2;;
esac
[[ "$apk" != "$out" && ! -e "$out" ]]
echo "$before  $apk" | sha256sum -c -
sdk="${ANDROID_HOME:?Android SDK}"
bt="${WBD_ANDROID_BUILD_TOOLS:-$sdk/build-tools/35.0.0}"
"$bt/apksigner" verify --print-certs "$apk" > /dev/null
w="$(mktemp -d "${RUNNER_TEMP:-/tmp}/h3045-coexist-build.XXXXXXXX")"
trap 'rm -rf -- "$w"' EXIT
mkdir -p "$w/dex" "$w/assets"
python3 - "$apk" "$manifest" "$w" "$source" "$arch" "$package" "$label" <<'PY'
from pathlib import Path, PurePosixPath
import re, sys, zipfile
apk, manifest, w = map(Path,sys.argv[1:4])
source,arch,pkg,label=sys.argv[4:]
with zipfile.ZipFile(apk) as z:
    assert z.testzip() is None and len(z.namelist())==len(set(z.namelist()))
    files=[x for x in z.namelist() if not x.endswith('/')]
    assets=[x for x in files if re.fullmatch(r"assets/native-"+arch+r"/[A-Za-z0-9_.-]+",x)]
    dex=[x for x in files if re.fullmatch(r"classes(?:[2-9][0-9]*)?\.dex",x)]
    assert dex and assets and z.read("assets/native-"+arch+"/SOURCE").decode().strip()==source
    assert len(assets)==sum(x.startswith("assets/") for x in files)
    for x in assets:
        p=w.joinpath(*PurePosixPath(x).parts)
        p.parent.mkdir(parents=True,exist_ok=True)
        p.write_bytes(z.read(x))
    for x in dex:
        (w/"dex"/x).write_bytes(z.read(x))
body=manifest.read_text(encoding="utf-8")
for old,new,want in [('package="org.wbdnext.rootclient"','package="'+pkg+'"',1),
                     ('android:label="WBD"','android:label="'+label+'"',1),
                     ('android:name=".RootClient','android:name="org.wbdnext.rootclient.RootClient',2)]:
    assert body.count(old)==want
    body=body.replace(old,new)
(w/"Manifest.xml").write_text(body,encoding="utf-8")
PY
if [[ -n "$diag_repo" ]]; then
  android_jar="$sdk/platforms/android-35/android.jar"
  mkdir -p "$w/classes" "$w/diagnostic-dex"
  find "$diag_repo/android/root-app/src" -type f -name '*.java' -print | sort > "$w/java-sources"
  javac -encoding UTF-8 --release 8 -cp "$android_jar" -d "$w/classes" @"$w/java-sources"
  jar cf "$w/classes.jar" -C "$w/classes" .
  "$bt/d8" --min-api 28 --lib "$android_jar" --output "$w/diagnostic-dex" "$w/classes.jar"
  javac -encoding UTF-8 --release 8 -cp "$w/classes:$android_jar" -d "$w/classes" \
    "$diag_repo/android/root-app/ci/RootNormalFecBriefTest.java" \
    "$diag_repo/android/root-app/ci/RootPostauthStageTest.java"
  java -cp "$w/classes" org.wbdnext.rootclient.RootNormalFecBriefTest
  java -cp "$w/classes" org.wbdnext.rootclient.RootPostauthStageTest
  mv "$w/dex" "$w/previous-dex"
  mv "$w/diagnostic-dex" "$w/dex"
fi
"$bt/aapt2" link -I "$sdk/platforms/android-35/android.jar" --manifest "$w/Manifest.xml" \
  --min-sdk-version 28 --target-sdk-version 35 --version-code "$version" --version-name "0.$version" \
  -A "$w/assets" -o "$w/base.apk"
(cd "$w/dex" && zip -q "$w/base.apk" classes*.dex)
"$bt/zipalign" -f 4 "$w/base.apk" "$w/aligned.apk"
keytool -genkeypair -keystore "$w/side-by-side.p12" -storetype PKCS12 -alias androiddebugkey \
  -storepass android -keypass android -keyalg RSA -keysize 2048 -validity 3650 \
  -dname "CN=WBD H$version Separate Qualification,O=WBD Next,C=US" >/dev/null 2>&1
mkdir -p "$(dirname "$out")"
"$bt/apksigner" sign --ks "$w/side-by-side.p12" --ks-pass pass:android --key-pass pass:android \
  --out "$out" "$w/aligned.apk"
"$bt/apksigner" verify --verbose --print-certs "$out" > "$w/signature.txt"
"$bt/aapt2" dump badging "$out" > "$w/badging.txt"
python3 - "$apk" "$out" "$w" "$source" "$arch" "$package" "$label" "$version" "$app_source" <<'PY'
from pathlib import Path
import hashlib,json,re,sys,zipfile
old,new,w=map(Path,sys.argv[1:4]); source,arch,pkg,label,version,app_source=sys.argv[4:]
digest=lambda path:hashlib.sha256(path.read_bytes()).hexdigest()
with zipfile.ZipFile(old) as a,zipfile.ZipFile(new) as b:
    assert b.testzip() is None and len(b.namelist())==len(set(b.namelist()))
    payload=lambda z:{x for x in z.namelist() if not x.endswith("/") and (x.startswith("assets/") or re.fullmatch(r"classes(?:[2-9][0-9]*)?\.dex",x))}
    assets=lambda z:{x for x in payload(z) if x.startswith("assets/")}
    assert assets(a)==assets(b) and all(a.read(x)==b.read(x) for x in assets(a))
    if version=="3045":
        assert payload(a)==payload(b) and all(a.read(x)==b.read(x) for x in payload(a))
    else:
        assert version=="3046" and a.read("classes.dex")!=b.read("classes.dex")
    assert a.read("AndroidManifest.xml")!=b.read("AndroidManifest.xml")
    body={x:hashlib.sha256(b.read(x)).hexdigest() for x in sorted(payload(b))}
report=(w/"signature.txt").read_text()
badging=(w/"badging.txt").read_text()
assert "Verifies" in report and "(APK Signature Scheme v3): true" in report and "Number of signers: 1" in report
assert f"package: name='{pkg}' versionCode='{version}' versionName='0.{version}'" in badging
assert f"application: label='{label}'" in badging
assert "launchable-activity: name='org.wbdnext.rootclient.RootClientActivity'" in badging
cert=re.search(r"Signer #1 certificate SHA-256 digest: ([a-f0-9]{64})",report).group(1)
receipt={"source_sha":source,"original_apk_sha256":digest(old),"apk_sha256":digest(new),
    "apk_size_bytes":new.stat().st_size,"package":pkg,"abi":arch,"version_name":"0."+version,"certificate_sha256":cert,
    "payload_byte_identical":version=="3045","payload_sha256":body,"signature":"v3 qualification; independent package and grant"}
if version=="3046":
    receipt.update(app_source_sha=app_source,native_assets_byte_identical=True,network_changes=False)
new.with_suffix(".json").write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf-8")
print("SIDE_BY_SIDE_PACKAGE",pkg,arch,receipt["apk_sha256"],cert)
PY
