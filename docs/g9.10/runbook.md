# G9.10 · Tái lập kiểm thử ORM và T-SQL

[Phạm vi](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [Tiêu chí](acceptance.md) · [Kết quả](results.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g910)

## Đọc hồ sơ đã lưu

Chạy từ gốc nhánh tích hợp có [manifest](../evidence/g9/e5f193e/g9.10/manifest.json) bằng Python 3.12, bật assertion. Hai lệnh đọc JSON và mã đã khóa tại chỗ, không cần PostgreSQL, Docker, SQL Server hoặc driver.

```bash
python3 -B docs/g9.10/verify.py --evidence-only
python3 -B docs/g9.10/verify.py
```

Lệnh đầu kiểm tính nhất quán của hồ sơ, kể cả lần bị dừng. Lệnh thứ hai yêu cầu thêm REG-910 đạt 53/53. Cả hai kiểm lại giá trị, metadata theo thứ tự, lệnh và bind trên từng client, các cặp đối chứng, liên kết F09–10, vòng đời, hai image và các bản ghi bị sửa có chủ ý trong bộ nhớ. Chạy ở bản chứa đúng nguồn đã khóa trong manifest. Khi mã hoặc dữ liệu kiểm thử đổi, dựng bộ hồ sơ mới.

## Dựng bản ghép sạch

Dùng Bash trên Linux, [toolchain và các binary đối chứng](../g9.8/runbook.md#chuẩn-bị-checkout-sạch), OpenSSL, jq, Docker và các tệp khóa. Ghim PostgreSQL 17.12. Bản đã đo dùng Rust 1.95.0, .NET SDK 10.0.405, Node 24.22.3, Python 3.12.14. Dành chỗ cho bản sao image do Docker VFS tạo theo từng container. Có thể chạy tuần tự. Chỉ dùng dữ liệu lab và TLS hai chặng.

Đặt `G99_BINARY` là Release mặc định [G9.9](../g9.9/runbook.md#dựng-bản-ghép-sạch) tại `4d7da84`. Kiểm SHA-256 theo [đối chứng](acceptance.md#tái-lập). Dùng đường dẫn tuyệt đối cho binary và thư mục đầu ra. `repo` giữ nhánh có tài liệu và bộ kiểm. Mọi lệnh live chạy từ checkout sạch của ứng viên.

```bash
set -euo pipefail
repo=$PWD
revision=e5f193e02071e69de3ce7469a907ab8111921b7d
w=$(mktemp -d)
out=$w/apps
orm=tests/clients/orm
mkdir "$out"
git worktree add --detach "$w/S6" "$revision"
cd "$w/S6"
test -z "$(git status --porcelain)"
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=3 CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
unset POSQL_PROFILE POSQL_LAB_PAGING POSQL_LAB_ORM
for path in "$orm/efcore" tests/clients/dotnet; do
  dotnet restore --locked-mode "$path"
  dotnet build -c Release --no-restore "$path"
done
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
cargo fmt --all --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-targets --all-features
cargo test --locked --offline --workspace --doc --all-features
cargo build --locked --offline --bin posql-server --features posql-server/catalog-lab
cp target/debug/posql-server "$w/labgw"
cargo build --locked --offline --release --bin posql-server --example pg_load \
  --example sales_load --example compiler_sql --example response_bench
gw=$w/s6gw
cp target/release/posql-server "$gw"
cargo build --locked --offline --release -p posql-bench
bash docs/g9.10/preflight.sh --lab --binary "$G99_BINARY"
sha256sum "$gw" "$w/labgw" "$orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"
test -z "$(git status --porcelain)"
```

Hỗ trợ cache đã điền sẵn, kể cả nguồn NuGet ngoại tuyến qua `--source` và npm qua `--offline`. Không bỏ khóa phụ thuộc. Giữ Release và bản quan sát riêng.

Để kiểm hồ sơ đầu tiên ở `fa4b6f2`, dùng mã và bộ kiểm tại commit tài liệu `e48a37c`. Giữ nguyên hai bước trượt. Khi dựng nhiều nhánh, tách target Cargo cho từng checkout để tránh dùng lại binary của nhánh khác.

## Kiểm tra sau review

Trước các nhóm ứng dụng và lịch 53 bước, đặt `G910_PREVIOUS` là đường dẫn tuyệt đối tới Release trước sửa ở `fa4b6f2`. Xác nhận SHA-256 và chạy trên máy rỗi. Script dùng chung driver giữa hai ứng viên, chỉ chạy một cặp. Dùng mốc WARMED và MEASURE để tách mẫu làm nóng, kiểm đủ số bản ghi sau khi hàng đợi log đã trống.

```bash
test "$(sha256sum "$G910_PREVIOUS" | cut -d' ' -f1)" = 8f12b9e6272c855c755542a7aeb0c279c36e5885cca1f692bab002fd3e9f2ff6
python3 -B docs/g9.10/cache.py --baseline "$G910_PREVIOUS" --candidate "$gw" --out "$out/cache.json"
```

Khi thử 10 phiên, ứng viên cần tái sử dụng cả câu không bảng và câu 256 hàng sau khi làm nóng. Kiểm lạnh và hủy nằm trong `tests/g7_pg.py`. Xem [ADR 0017](../decisions/0017-static-select.md). Giữ nguyên hai bài LOAD-01 của 53 bước.

## Ứng dụng và vòng đời

```bash
python3 docs/g9.10/drain.py --binary "$gw" --previous "$G99_BINARY" --out "$out/drain910.json"
python3 "$repo/docs/g9.10/width.py" --binary "$gw" --out "$out/width910.json"
python3 "$orm/g910.py" --binary "$gw" --out "$out/matrix910.json"
python3 "$orm/compose910.py" --binary "$gw" --out "$out/compose910.json"
python3 "$orm/observe910.py" --binary "$w/labgw" --out "$out/rpc910.json"
python3 "$orm/observe910.py" --binary "$w/labgw" --format9 --out "$out/rpc910v9.json"
python3 "$orm/life910.py" --binary "$gw" --lab "$w/labgw" --out "$out/life910.json"
python3 "$orm/pg910.py" --out "$out/pg910.json"
python3 "$orm/verify_c910.py" "$out/pg910.json" --sha "$revision" --mutations
python3 "$orm/g910.py" --format9 --binary "$gw" --out "$out/format9.json"
python3 "$orm/g910.py" --format9 --binary "$G99_BINARY" --out "$out/rollback910.json"
python3 "$orm/verify_d910.py" "$out" "$revision" "$(sha256sum "$gw" | cut -d' ' -f1)"
cmp "$gw" target/release/posql-server
```

`matrix910` kiểm cả lịch sử đọc. `drain910` giữ cùng cụm PostgreSQL khi chuyển từ format 10 về 9. Chỉ quản trị viên của fixture tạm đổi hai đơn ở phép thử F10, sau đó hoàn dữ liệu trước khi chạy cặp đối chứng. So định danh cụm, bảng và nội dung bảy bảng trước và sau. Mỗi tiến trình nhận SIGTERM khi một truy vấn đang chờ khóa.

Để tái lập [các bước lập trình](../streams/d-integration.md#bàn-giao-g910), dùng checkout đúng SHA từng bước, `--focus --stage N` và thư mục trống. Tại S0 dùng cả `--format9 --focus` trên hai binary v9 và `--focus --stage 0` trên ứng viên v10. S2–4 được giao chung và kiểm theo từng nhóm trong cùng ma trận. Không diễn giải một lần chạy trên S6 thành kết quả của SHA trung gian.

## Hồi quy và hai image

1. Trên cùng ứng viên, tiếp tục [tiền kiểm và các nhóm G9.9](../g9.9/runbook.md#ma-trận-và-vòng-đời) và [G9.1–8](../g9.9/runbook.md#hồi-quy-reg-99), gồm bản đối chứng và rollback mỗi format. Chạy `dispatch.sh` và các preflight cũ như phần dựng G9.9. Dùng lịch G9.10 bên dưới cho 53 bước. Không khởi chạy thêm một lịch cho từng mốc cũ.
2. Chuẩn bị [các đường dẫn đối chứng G4–8](../g9.2/runbook.md#nối-với-53-bước-chức-năng). Lệnh `--prepare` dừng trước `g5-lab`. Dừng các tác vụ khác trước `--resume`. Lịch chạy kết thúc bằng LOAD-01 CI rồi mặc định. Không chạy `screen` hay 207 đường.
3. [Runner](regression.py) lưu SHA log và mã thoát từng bước. Khi bước nhạy thời gian lỗi, runner giữ lỗi, chạy tiếp các bước độc lập và trả mã khác 0. Giữ nguyên thư mục, đọc `checks.json` và [quy tắc giải thích](regression.md). Chỉ niêm phong khi 53 bước đạt và phần chức năng đầy đủ.

```bash
args=(--out "$w/run" --logs "$w/logs" --g4 "$g4" --g5 "$g5" --g6 "$g6"
      --g7 "$g7" --g8 "$g8" --old "$old" --g7src "$g7src"
      --g7target "$g7target" --g8target "$g8target")
python3 docs/g9.10/regression.py "${args[@]}" --prepare
python3 docs/g9.10/regression.py "${args[@]}" --resume
```

Chạy mỗi image đúng một lần cho từng format. Nếu dựng sớm để chạy song song, đối chiếu lại ID trong hai báo cáo profile tĩnh với ID đã dùng cho lab. Bản nguồn dùng Dockerfile và SHA ứng viên. Bản ngoại tuyến dùng `deploy/build-local.sh` với cùng Release. Không bật feature quan sát.

```bash
for kind in source offline; do
  image=$(jq -er .image "$w/run/functional/$kind-sales.json")
  test "$image" = "$(jq -er .image "$w/run/functional/$kind-customers.json")"
  test "$image" = "$(docker inspect "$image" --format '{{.Id}}')"
  python3 "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  for version in 92 93 94 95 96 97 98 99 910; do
    python3 "$orm/g$version.py" --image "$image" --out "$out/image$version-$kind.json"
  done
done
```

Để chẩn đoán riêng hai bước 19–20, dùng `python3 docs/g9.10/quick.py --g7 "$g7" --candidate "$gw" --out "$w/diagnosis.json"` trên máy rỗi. Dùng [cách đo theo tầng của G9.9](../g9.9/runbook.md#chẩn-đoán-nếu-load-01-vượt-ngưỡng) với baseline v9 cho LOAD-01. Giữ các phép chẩn đoán ngoài điểm hồi quy. Chỉ lưu số liệu, hash và lỗi đã lọc.

### Giữ kết quả khi một bước lỗi

Nếu một bước bị lỗi, giữ cả `checks.json` và log. Dùng `--resume` với cùng đối số sau khi mọi kiểm thử khác kết thúc. Runner bỏ qua cả bước đã qua lẫn bước đã trượt và không thể tạo `functional/coverage.json` khi còn lỗi. Với BACK-05, chạy riêng một lần trên máy rỗi bằng `python3 tests/g5_lab.py --g4 "$g4" --out "$out/drain-g5.json"`. Giữ file này ở nhóm chẩn đoán, bên ngoài `run/legacy`.

Để so lần chẩn đoán G7 với đúng chương trình khách của G9.9, dùng checkout sạch riêng tại cùng SHA S6. Đặt bản client đã lưu vào `tests/clients/dotnet/bin/Release/net10.0/`, kiểm SHA-256 của `PoSQL.Smoke.dll` với [manifest G9.9](../evidence/g9/4d7da84/regression/quick/manifest.json) trước khi chạy `quick.py`. Cùng mã nguồn .NET dựng ở đường dẫn khác có thể tạo tệp khác hash. Giữ riêng bằng chứng từng lần và không dùng chúng để hoàn tất lịch 32 bước.

### Chẩn đoán riêng lượt 23–24 sau khi chấm

Trên `e5f193e`, lỗi 50002 ở lượt 24 nên dùng đúng cặp 23–24. Giữ nguyên client của ứng viên và hai Release. Tạo bản sao công cụ trong thư mục tạm để chọn đúng cặp. Chạy từ gốc checkout sạch, sau khi mọi phép đo khác đã kết thúc. Không ghép kết quả này vào `run/quick`.

```bash
sed -e 's/^ROOT = .*/ROOT = Path.cwd()/' -e 's/19–20/23–24/g' \
  -e 's/18:20/22:24/g' -e 's/enumerate(steps, 19)/enumerate(steps, 23)/' \
  docs/g9.10/quick.py > "$w/quick24.py"
python3 -B "$w/quick24.py" --g7 "$g7" --candidate "$gw" --out "$out/quick24.json"
```

Với hồ sơ này, `verify.py --evidence-only` phải trả 0. Chế độ nghiệm thu phải trả 1 và ghi `REG-910 remains open for quick`. Kết quả đủ 53/53 mới được niêm phong.
