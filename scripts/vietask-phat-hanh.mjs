// Phát hành VieTask (.github/workflows/build.yml, job "phat-hanh").
//
//   node scripts/vietask-phat-hanh.mjs so-phien-ban <phiên bản>
//       Ghi số phiên bản vào các tệp của dự án. Bản thử có đuôi, ví dụ
//       0.12.0-beta.1; kênh ổn định không nhận bản có đuôi.
//   node scripts/vietask-phat-hanh.mjs can-phat-hanh
//       In release=true khi phiên bản này chưa phát hành và đã có khóa công khai.
//   node scripts/vietask-phat-hanh.mjs ghi-chu <thư mục>
//       Ghi nội dung thay đổi của từng ngôn ngữ, chờ ký.
//   node scripts/vietask-phat-hanh.mjs dong-goi <ghi chú đã ký> <bộ cài> <thư mục ra>
//       Ghi bản kê (manifest-v2.json) và các tệp nội dung thay đổi kèm chữ ký.
//   node scripts/vietask-phat-hanh.mjs mo-ta
//       In phần mô tả của trang phát hành.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { changelogEntries } from "./lib/release-notes.ts";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const at = (path) => join(root, path);
const read = (path) => readFileSync(at(path), "utf8");
const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/;
const REPOSITORY = "aqwezdc/VieTask";
/** Các ngôn ngữ của ứng dụng (argus_app::edition::LANGUAGES). */
const LOCALES = ["vi-VN", "en-US"];
/** Ứng dụng nhận nhiều nhất chừng này phiên bản trong một lần xem. */
const RELEASES = 10;

function fail(message) {
  console.error(`[lỗi] ${message}`);
  process.exit(1);
}

const app = () => JSON.parse(read("resources/app.json"));
const version = () => app().version;

/** Mục của bản này rồi tới các bản trước. Bản thử dùng mục của bản nó hướng tới. */
function entries(locale) {
  const all = changelogEntries(read(`changelog/${locale}.md`));
  const own = version();
  const index = all.findIndex((entry) => entry.version === own.split("-")[0]);
  if (index < 0 || !all[index].notes) fail(`changelog/${locale}.md chưa có mục cho ${own.split("-")[0]}`);
  return all.slice(index, index + RELEASES).map((entry, i) => ({
    version: i ? entry.version : own,
    date: entry.date,
    notes: entry.notes,
  }));
}

function setVersion(next) {
  if (!SEMVER.test(next ?? "")) fail(`"${next}" không phải số phiên bản`);
  const replace = (file, pattern) => {
    const text = read(file);
    if (!pattern.test(text)) fail(`không thấy số phiên bản trong ${file}`);
    writeFileSync(at(file), text.replace(pattern, `$1${next}$2`));
  };
  replace("Cargo.toml", /^(version = ")[^"]+(")/m);
  for (const file of ["package.json", "resources/app.json"]) replace(file, /^(\s*"version": ")[^"]+(")/m);
  execFileSync("cargo", ["update", "--workspace", "--offline"], { cwd: root, stdio: "inherit" });
  console.log(`Đã đổi sang ${next}`);
}

async function needed() {
  const { updater } = app();
  const own = version();
  let release = false;
  if (!SEMVER.test(own)) fail(`"${own}" không phải số phiên bản`);
  if (!updater.pubkey) {
    console.error("Chưa có khóa công khai trong resources/app.json: chỉ tạo bộ cài, không phát hành.");
  } else {
    const response = await fetch(`https://api.github.com/repos/${REPOSITORY}/releases/tags/v${own}`, {
      headers: { authorization: `Bearer ${process.env.GH_TOKEN}`, accept: "application/vnd.github+json" },
    });
    if (response.status !== 404 && !response.ok) fail(`GitHub trả về HTTP ${response.status}`);
    release = response.status === 404;
    if (!release) console.error(`${own} đã phát hành rồi: muốn phát hành tiếp thì tăng số phiên bản.`);
    else for (const locale of LOCALES) entries(locale);
  }
  console.log(`release=${release}`);
  console.log(`version=${own}`);
}

const notesName = (locale) => `release-notes.${locale}.json`;

function writeNotes(dir) {
  if (!dir) fail("thiếu thư mục");
  mkdirSync(dir, { recursive: true });
  for (const locale of LOCALES) {
    const text = JSON.stringify({ version: version(), locale, releases: entries(locale) });
    if (Buffer.byteLength(text) > 256 * 1024) fail(`nội dung thay đổi ${locale} quá dài`);
    writeFileSync(join(dir, notesName(locale)), text);
  }
}

function pack(notes, setup, out) {
  if (!out) fail("thiếu tham số");
  const own = version();
  const name = `VieTask_${own}_x64-setup.exe`;
  if (basename(setup) !== name) fail(`bộ cài phải tên là ${name}`);
  const signature = (file) => {
    if (!existsSync(`${file}.sig`)) fail(`thiếu chữ ký của ${file}`);
    return readFileSync(`${file}.sig`, "utf8").trim();
  };
  mkdirSync(out, { recursive: true });
  for (const locale of LOCALES) {
    const file = join(notes, notesName(locale));
    const envelope = { releaseNotes: readFileSync(file, "utf8"), signature: signature(file) };
    writeFileSync(join(out, notesName(locale)), JSON.stringify(envelope));
  }
  const entry = {
    signature: signature(setup),
    url: `https://github.com/${REPOSITORY}/releases/download/v${own}/${encodeURIComponent(name)}`,
  };
  const manifest = {
    version: own,
    pub_date: new Date().toISOString(),
    platforms: { "windows-x86_64-nsis": entry, "windows-x86_64": entry },
    notes: LOCALES,
  };
  writeFileSync("manifest-v2.json", JSON.stringify(manifest, null, 2));
}

function describe() {
  const [own] = entries("vi-VN");
  console.log(`${own.notes}

---

**Cài lần đầu:** tải \`VieTask_${own.version}_x64-setup.exe\` bên dưới rồi chạy. Windows có thể hiện cảnh báo SmartScreen vì bộ cài chưa có chứng chỉ thương mại; hãy so mã SHA-256 với \`SHA256SUMS.txt\` nếu muốn chắc chắn.

**Đã cài từ 0.11.0 trở lên:** mở Cài đặt → Cập nhật, không cần tải ở đây.

VieTask dựa trên [Argus](https://github.com/Ray-lea/Argus), giấy phép AGPL-3.0-or-later. Mã nguồn của đúng bản này nằm ở thẻ \`v${own.version}\`.`);
}

const [command, ...args] = process.argv.slice(2);
const commands = {
  "so-phien-ban": () => setVersion(args[0]),
  "can-phat-hanh": needed,
  "ghi-chu": () => writeNotes(args[0]),
  "dong-goi": () => pack(...args),
  "mo-ta": describe,
};
if (!commands[command]) fail(`lệnh: ${Object.keys(commands).join(", ")}`);
await commands[command]();
