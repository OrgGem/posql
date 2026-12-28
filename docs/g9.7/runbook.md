# G9.7 · Chạy lại kiểm thử chức năng

[Phạm vi](../g9.7.md) · [Nghiệm thu](acceptance.md) · [Quy tắc dịch và kiểm chứng](../decisions/0013-g97.md)

Mục tiêu là kiểm tra đường đọc ORM và T-SQL qua gateway Rust trên catalog v7, từ lệnh do ứng dụng gửi đến dữ liệu nhận lại. Lab dùng PostgreSQL tạm và dữ liệu tổng hợp. Chưa đối chiếu SQL Server thật hay ứng dụng production. **Staging mở 0/11. Hoãn PERF-08 và 207 đường.** Không chạy lịch BENCH hoặc `screen`.

## Kiểm ngoại tuyến

Từ gốc **commit tài liệu có đủ hồ sơ**, chạy Python 3.11+ với assertion bật. Lệnh này kiểm tra chứng cứ đã lưu. Phần tiếp theo hướng dẫn chạy dịch vụ trên SHA mã nguồn đã ghim.

```bash
python3 -B docs/g9.7/verify.py --evidence-only
python3 -B docs/g9.7/verify.py
```

Lệnh đầu kiểm cả các lượt LOAD-01 thất bại, trả 0 khi hồ sơ khớp với dữ liệu đã lưu. Lệnh sau kiểm trạng thái nghiệm thu và **trả 1** trên hồ sơ này. REG-97 còn mở vì cả `default` và `ci` đều vượt ngưỡng. Không có `regression/manifest.json` được niêm phong. Mục `regression` trong [manifest ứng dụng](../evidence/g9/226528c/g9.7/manifest.json) lưu hash và trạng thái của từng nhóm riêng. Để tra chi tiết xem [kết quả](results.md#hồi-quy).

## Chuẩn bị checkout sạch

Dùng Bash trên Linux, Git có đủ lịch sử, jq, sha256sum, OpenSSL, Rust 1.95.0 kèm rustfmt và Clippy, Python 3.12, .NET SDK 10.0.405 và Node.js 24. Docker cục bộ cần BuildKit, `postgres:17-bookworm` đúng PostgreSQL 17.12 và `rhysd/actionlint:1.7.9` cho hồi quy cũ. Xem [chuẩn bị cache và image](../g9.6/runbook.md#chuẩn-bị-lab-mới). Kiểm dung lượng Docker, Cargo và thư mục tạm. Dùng cùng shell cho các khối bên dưới.

Mỗi lần chạy dùng một thư mục kết quả mới bên ngoài repo. Runner tự tạo chứng thư và thông tin đăng nhập tạm, bật TLS ở hai chặng và đóng kết nối sau mỗi bài. Chỉ mở cổng lab trên loopback. Không cung cấp chuỗi kết nối tới database đang sử dụng. Giữ log thô ở ngoài hồ sơ bàn giao.

```bash
set -euo pipefail
repo=$PWD
w=$(mktemp -d)
mkdir "$w/apps"
out=$w/apps
orm=tests/clients/orm
revision=226528c7160b77ceb41da6c3e57de531cf5cb4db
git worktree add --detach "$w/S6" "$revision"
cd "$w/S6"
test "$(git rev-parse HEAD)" = "$revision"
test -z "$(git status --porcelain)"
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
unset POSQL_PROFILE POSQL_LAB_PAGING POSQL_LAB_ORM
(cd docs/g9.7 && sha256sum -c inputs.sha256)
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
```

EF Core và Dapper cùng dùng SqlClient. Tedious là driver TDS độc lập. C# và JavaScript là mã client thử, Python điều phối lab.

## Dựng và kiểm Rust

Nạp sẵn gói Cargo theo `Cargo.lock` để dùng `--offline`. Giữ nguyên các binary và client sau khi dựng. Chỉ [bộ quan sát RPC](../../tests/clients/orm/observe97.py) và các bộ quan sát của mốc cũ dùng gateway `catalog-lab`. Ma trận ứng dụng chạy Release. Việc build `posql-bench` phục vụ kiểm công cụ của bộ cũ, không khởi động phép đo.

```bash
bash "$repo/docs/g9.7/dispatch.sh"
cargo fmt --all --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-targets --all-features | tee "$w/alltests.log"
cargo test --locked --offline --workspace --doc --all-features | tee "$w/alldocs.log"
python3 -B -m unittest discover -s tests -p test_g97.py -v
cargo build --locked --offline --bin posql-server --features posql-server/catalog-lab
cp target/debug/posql-server "$w/labgw"
examples=(--example pg_load --example sales_load --example compiler_sql --example response_bench)
cargo build --locked --offline --release --bin posql-server "${examples[@]}"
gw=$w/s6gw
cp target/release/posql-server "$gw"
cargo build --locked --offline --release -p posql-bench
cp target/release/posql-bench "$w/bench"
sha256sum "$gw" "$w/labgw" "$w/bench" "$orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"
test -z "$(git status --porcelain)"
```

Các test Rust [về TDS](../../crates/posql-server/src/typed_rpc/orm.rs) và [giới hạn biểu thức](../../crates/posql-compiler/src/catalog/read_tests.rs) nằm trong bộ `--all-features`. [Bộ kiểm quy trình](../../tests/test_g97.py) cố tình đổi dữ liệu và thứ tự bước để xác nhận bộ chấm phát hiện lỗi. Các test Rust được đánh dấu `ignored` vì cần fixture riêng phải chạy thêm qua các lệnh PG và hồi quy bên dưới.

## Đối chứng format 6

Để kiểm BASE-97, dùng Release G9.6 tại `b33ee2c` với **cùng client của G9.7**. Khối dưới dựng bản đối chứng trong worktree riêng. Nếu đã có binary, đặt `v6` bằng đường dẫn tuyệt đối tới tệp đó và bắt đầu ở dòng `hash6=`. Băm phải khớp [hồ sơ gốc](../evidence/g9/b33ee2c/g9.6/steps.json). Nếu thiếu bản đúng băm, ghi phép so đó chưa xác minh và vẫn chạy độc lập các ca v7.

```bash
git -C "$repo" worktree add --detach "$w/G96" b33ee2cbcd3522b16ab60392056aafdc135633d8
(
  cd "$w/G96"
  export CARGO_TARGET_DIR="$PWD/target"
  cargo build --locked --offline --release --bin posql-server "${examples[@]}"
)
v6=$w/G96/target/release/posql-server
hash6=$(jq -er '.[6].gateway' docs/evidence/g9/b33ee2c/g9.6/steps.json)
echo "$hash6  $v6" | sha256sum -c -
python3 -B "$orm/g97.py" --format6 --binary "$v6" --out "$out/base97.json"
```

Xem thêm [tiền kiểm trên checkout kế hoạch](acceptance.md#cách-tái-lập) để so 48 lệnh EF với bộ dịch v6 và kiểm lại đáp án bằng SQL PostgreSQL viết độc lập.

## Nghiệm thu G9.7

Chạy trong `$w/S6`, đặt từng `--out` vào đường dẫn mới. Không dùng `--focus` khi nghiệm thu vì tùy chọn này bỏ các ca cũ và CTE.

```bash
python3 -B "$orm/g97.py" --binary "$gw" --out "$out/matrix97.json"
python3 -B "$orm/observe97.py" --binary "$w/labgw" --out "$out/rpc97.json"
python3 -B "$orm/observe97.py" --format6 --binary "$w/labgw" --out "$out/rpc97v6.json"
python3 -B "$orm/compose97.py" --binary "$gw" --out "$out/compose97.json"
# Chạy công cụ kèm tài liệu, giữ nguyên cwd của ứng viên sạch.
python3 -B "$repo/docs/g9.7/rejections.py" --binary "$gw" --out "$out/rejections.json"
python3 -B "$orm/pg97.py" --out "$out/pg97.json"
python3 -B "$orm/verify_c97.py" "$out/pg97.json"
python3 -B "$orm/life97.py" --binary "$gw" --out "$out/life97.json"
python3 -B "$orm/g97.py" --format6 --binary "$gw" --out "$out/format6.json"
python3 -B "$orm/g97.py" --format6 --binary "$v6" --out "$out/rollback97.json"
cmp "$gw" target/release/posql-server
test -z "$(git status --porcelain)"
```

| Bài kiểm | Điều kiện đọc kết quả |
|---|---|
| APP-97, META-97, FLOW-97 | [Ma trận](../../tests/clients/orm/g97.py) trả đúng 516 lần đọc cũ và 144 lần đọc mới, cộng riêng 16 CTE. Mỗi client có 220 lần đọc, 451 hàng, 52 tập rỗng. Kiểm riêng 12 quy trình, 51 bước, 27 liên kết và 8 lần thử lại COUNT có điều kiện. Nếu một quy trình lỗi, giữ `matrix97.failed.json` để xác định bước đầu tiên hỏng. |
| RPC-97, REJ-97 | So tên, loại, thứ tự bind, slot và vai trò. Trên 144 lệnh mới, v7 chạy đủ 144. Với v6, EF chạy 18, Dapper 23, Tedious 23. 80 lệnh còn lại trả 50001 trước PG. [REJ-97](rejections.py) thử thêm 14 ca cận hợp lệ và 22 cặp từ chối rồi đọc tiếp trên cùng phiên. |
| COMPOSE-97 | [Schema thay tên và ID](../../tests/clients/orm/compose97.py) kiểm JOIN, IN, CASE, tiền tố, nhóm, trang và tra cứu PK ghép. Cùng một tham số CASE đi qua 7 → NULL → 0 phải giữ cờ nullable. |
| PG-97, CACHE-97 | [Bộ chạy PG](../../tests/clients/orm/pg97.py) gọi trực tiếp test Rust cần fixture riêng, kiểm thu quyền, biến đổi kiểu, PK/FK, OID, attnum và thay đổi dữ liệu sau prepare. Bộ kiểm yêu cầu 30 lần thấy phiên rỗi không giữ khóa, hai lần chờ khóa và hết phiên sau cùng. |
| TEXT-97, LIFE-97, SNAP-97 | [Bộ chạy vòng đời](../../tests/clients/orm/life97.py) kiểm Unicode, hủy, ngắt kết nối, timeout, reload và khởi động lại với v6. Kiểm cận 1.000/1.001 hàng và 1 MiB. Lỗi muộn 50002 yêu cầu bỏ toàn bộ tập kết quả. |

So từng kết quả trên v6 trước và sau khi quay lui. Trên v7 chỉ so phần cũ với đối chứng, phần mới dùng [đáp án riêng](cases.json). Lệnh sau giả định đã có đủ cả ba báo cáo format 6.

```bash
PYTHONPATH="$orm" python3 -B - "$out" <<'PY'
import json, sys
from pathlib import Path
import g97, life97, observe97

def read(name):
    return json.loads((Path(sys.argv[1]) / (name + ".json")).read_text())

v7 = read("matrix97")
g97.verify_reads(v7["matrix"], 6)
g97.verify_replay(v7["replay"], v7["matrix"])
g97.verify_flows(v7["flows"], v7["matrix"])
for name in ("rpc97", "rpc97v6"):
    observe97.verify(read(name))
life97.verify(read("life97"))
base, current, rollback = map(read, ("base97", "format6", "rollback97"))
for key in ("legacy", "cte", "matrix"):
    assert base[key] == current[key] == rollback[key], key
    if key != "matrix":
        assert base[key] == v7[key], key
print("PASS BASE-97 APP-97 FLOW-97 RPC-97 LIFE-97")
PY
```

Tham số `6` của `verify_reads` là bước S6. Catalog đọc ở `matrix97.json` vẫn là format 7. Để tái lập từng bước S0–S5, dùng SHA và binary tương ứng của từng bước. Chỉ đổi cờ `--stage` trên binary cuối không khôi phục các thay đổi giữa các bước.

## Hồi quy REG-97

1. Chuẩn bị đối chứng [G9.1–G9.5](../g9.6/runbook.md#chuẩn-bị-lab-mới) dưới tên `$w/v1` đến `$w/v5`, mỗi checkout có target riêng. Các bước tiếp theo chạy ở `$w/S6`.
2. Chạy hai khối [G9.1–G9.4](../g9.4/runbook.md#client-ứng-dụng-trong-lab) rồi khối [G9.5](../g9.5/runbook.md#client-ứng-dụng-trong-lab). Các lệnh đó dùng tên tệp khác, chuẩn bị như dưới đây.
3. Chạy G9.6 ở S6 của ứng viên G9.7. Dùng [khối G9.6](../g9.6/runbook.md#dựng-và-kiểm-chức-năng-s0s6) từ vòng lặp `for tool in map96 walk96 stream96` đến hết `verify_c96.py`, gồm kiểm PG và kế hoạch S/M/L. Đặt `n=6`. Giữ các biến và tệp sau trong suốt lượt chạy.

```bash
out=$w/apps
g91_binary=$w/v1
g92_binary=$w/v2
g93_binary=$w/v3
g94_binary=$w/v4
cp "$w/labgw" "$out/labgw"
cp "$w/s6gw" "$out/candidate-release"
# Chạy hai bộ G9.1–G9.4 và G9.5 tại đây.
n=6
gw=$w/s6gw
python3 -B "$orm/g96.py" --stage 6 --binary "$gw" --out "$out/matrix96.json"
python3 -B "$orm/g96.py" --remap --binary "$gw" --out "$out/renamed96.json"
python3 -B "$orm/g96.py" --format5 --binary "$gw" --out "$out/legacy96.json"
python3 -B "$orm/observe96.py" --binary "$w/labgw" --out "$out/rpc96.json"
# Chạy khối G9.6 từ map96 tới verify_c96.py tại đây.
PYTHONPATH="$orm" python3 -B -c 'import sys, verify_a96 as v; from pathlib import Path; v.check(Path(sys.argv[1]))' "$out"
```

Chạy [53 bước chức năng](../g9.2/runbook.md#nối-với-53-bước-chức-năng) với `out=$w` trong riêng khối đó. Dùng các biến đường dẫn đối chứng G4–G8.1 theo hướng dẫn, riêng G8 tại `b5d0933` dựng thêm `--example pg_load --example sales_load`. Dừng ở `seal`. Nếu có lỗi môi trường, giữ log và chỉ dùng `--resume` khi SHA và các đối chứng không đổi. Kiểm hai image theo ID trong manifest khi đủ 53 bước. Trên G9.7, `LOAD-01` đã chặn quy trình niêm phong. Lab chuyển thứ tự `ci` và `default` xuống sau 51 bước khác, giữ nguyên toàn bộ lệnh, đối chứng, thời lượng, ngưỡng và lịch sử. Xem [trình điều phối](regression.py). Nếu cần lặp lại thứ tự này, thay riêng `python3 -u tests/g81_checks.py` bằng `python3 -u "$repo/docs/g9.7/regression.py"` với cùng đối số của hướng dẫn và chạy từ checkout ứng viên. Nếu `default` thất bại, cất riêng JSON từng lần thử trước khi dùng `--resume --ci-first` để đo nốt `ci`. Lệnh giữ mã thoát khác 0 khi có bài chưa đạt. Khi chưa có manifest, chỉ dùng hai ID từ kết quả TLS đã kiểm cho cả Customers và Sales để chạy ma trận ứng dụng độc lập.

```bash
out=$w/apps
cmp "$w/s6gw" target/release/posql-server
for kind in source offline; do
  image=$(jq -er .image "$w/run/functional/$kind-sales.json")
  test "$(jq -er .image "$w/run/functional/$kind-customers.json")" = "$image"
  test "$(docker inspect "$image" --format '{{.Id}}')" = "$image"
  python3 -B "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  for version in 92 93 94 95 96 97; do
    python3 -B "$orm/g$version.py" --image "$image" --out "$out/image$version-$kind.json"
  done
done
test "$(git rev-parse HEAD)" = "$revision"
test -z "$(git status --porcelain)"
```

Mỗi image cần qua đủ bảy format. Số lần đọc theo thứ tự là 30, 84, 180, 324, 420, 516 và 660. Từ format 5, kiểm riêng thêm 16 CTE. Giữ kết quả mới dưới `$w` và giữ nguyên hồ sơ gốc. Nếu thiếu đối chứng, sai hash hoặc hỏng ca kiểm, ghi riêng phần còn mở trước khi bàn giao.
