# Chạy lại G8.1 trong lab

**D chịu trách nhiệm cho một bản ghép sạch.** [Kế hoạch đã đẩy](https://github.com/OrgGem/posql/tree/plan/g8.1) khóa tiêu chí tại `d601ffd30f1efee84bd48c2fef3efdb4b839f529`. [Bộ kiểm](../../tests/g81_checks.py) và [bộ chấm](../../tests/g81_verify.py) dùng PostgreSQL tạm, TLS hai chặng khi giao thức yêu cầu và dữ liệu tổng hợp. Giữ G7 trong lab cho đến khi đạt [19 tiêu chí](acceptance.md). Không kết nối staging.

**Trạng thái hiện tại.** [Chốt khối chức năng](results.md) ở bước `seal`. Đã hoãn cả lượt sàng lọc mới và lượt 207 đường để ưu tiên [G9](../g9.md). Các bước đo tiếp theo được lưu để chạy khi mở lại.

## Chuẩn bị

- Dùng checkout sạch có đủ lịch sử, Rust 1.95.0, .NET SDK 10.0.405, SqlClient 6.1.8, Docker với BuildKit, `postgres:17-bookworm` đúng [digest](../../tests/g7_pg.py), `rhysd/actionlint:1.7.9` và [điều kiện dựng image](../../deploy/README.md).
- Dựng từng đối chứng bằng `cargo build --locked --release --bin posql-server` trong worktree riêng, kể cả Cargo target. Không chia sẻ đầu ra build giữa các commit. Dùng [lệnh dựng G8](../g8/benchmark.md) và bổ sung G4, G8. Xác minh SHA đầy đủ bằng `git rev-parse HEAD` trước khi gán đường dẫn. `g4` = 753cbb1, `g5` = 316658d, `g6` = 22b6e86, `g7` = f31d5a7, `g8` = b5d0933, `old` = 519a6cc. `old` chỉ dùng cho chẩn đoán G7 trước đây.
- Gán `base` cho thư mục mới ngoài repo, `g7src` cho checkout G7, `tools` cho checkout dùng đo sàng lọc. Biến `g4` đến `g8` và `old` trỏ tới binary tuyệt đối. Hai lượt chẩn đoán phải dùng cùng bộ công cụ, cùng DLL Release, cùng cây mã nguồn client với bản ghép và cùng máy. Dựng DLL ở `$tools/tests/clients/dotnet` với `dotnet restore --locked-mode` và `dotnet build --no-restore -c Release`. DLL chính thức được dựng lại trong checkout ứng viên. SDK ghi SHA Git vào assembly, nên lưu cả hai băm.
- Giữ cùng giới hạn CPU, bộ nhớ và PG ở hai phía. Nếu chạy với `taskset`, đặt `POSQL_LAB_PIN_PG=1` trong chính shell đó để PG thừa kế tập CPU. Tắt các tác vụ build và đo khác trên máy khi chấm. Thư mục log thô phải nằm ngoài thư mục bàn giao.

## Sàng lọc, hồi quy và khóa bản

Chạy từ gốc repo bằng Bash. Các đường chẩn đoán G7/G8 chỉ để xác định triệu chứng. Đọc tệp `result.json` kể cả khi trượt. Với hai nhóm, chỉ khi đủ 6 đường hiệu chuẩn ổn định mới được đo tiếp. [Quy tắc](performance.md) yêu cầu lưu riêng mọi lượt dở.

```bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1 CARGO_TARGET_DIR="$PWD/target"
out="$base/run"
mkdir -p "$out"/diagnosis/{g8,g81}
controls=(--g5 "$g5" --g6 "$g6" --g7 "$g7")
screen() {
  local label=$1 binary=$2 group rc
  for group in customers sales; do
    rc=0
    python3 "$tools/tests/g81_diagnose.py" --g7 "$g7" --candidate "$binary" \
      --workload "$group" --out "$out/diagnosis/$label/$group" || rc=$?
    if ((rc)); then
      test "$label" = g8
      grep -q '"pairs":' "$out/diagnosis/$label/$group/result.json"
    fi
  done
}
screen g8 "$g8"
python3 tests/g81_checks.py --out "$out" --logs "$base/logs" \
  --g4 "$g4" "${controls[@]}" --old "$old" --g8 "$g8" --g7src "$g7src" \
  --g7target "$base/target-g7" --g8target "$base/target-g8"
python3 tests/g81_verify.py seal "$out" "${controls[@]}" --screen-source "$tools"
screen g81 "$CARGO_TARGET_DIR/release/posql-server"
python3 tests/g81_verify.py screen "$out"
```

- `checks.json` ghi giờ UTC, lệnh theo mẫu, mã thoát, thời lượng và băm log theo lần chạy. Nếu cần chạy lại sau lỗi môi trường, chuyển riêng đầu ra dở của bước lỗi sang thư mục lưu, giữ `checks.json`, thêm `--resume`. Công cụ từ chối đổi SHA hoặc binary đối chứng. Mỗi bước G4, G5 lab, G6 PG, G7 lab, G7 PG, M, LIMIT và đo compiler có nhiệm vụ riêng. `functional/coverage.json` liệt kê cả tám test Rust bỏ qua khi chạy mặc định.
- `manifest.json` khóa băm binary, công cụ, hai image và hồ sơ chức năng. Trong hai nhóm sàng lọc, trường `revision` là SHA công cụ, `sha256.g8` là binary thực tế tại từng lượt. Qua 9/9 cặp ở lượt G8.1 mới được tiếp tục. Không trộn các đường sàng lọc vào quyết định tải.
- [CI thủ công](../../.github/workflows/g8.yml) chạy hồi quy, đo và tổng hợp tải bằng một bộ Release. Các đợt sàng lọc, chẩn đoán G7 cũ, đo TLS của response_bench và quyết định 19 mã thực hiện trong lab. CI nhanh khi push giữ nguyên phạm vi.

## 207 đường chính thức và phát lại

```bash
python3 -u tests/g81_series.py all --out "$out" "${controls[@]}" --calibrations 4
python3 tests/g81_verify.py replay "$out" --write
python3 tests/g81_verify.py replay "$out"
```

Đọc `progress.json` ở gốc cho toàn đợt và trong từng nhóm cho pha cụ thể. Đọc kết quả sau khi tiến trình kết thúc, kể cả khi mã thoát 1 do trượt ngưỡng. Chỉ dùng `--write` khi tạo bản tổng hợp lần đầu. Phát lại mặc định chỉ đọc. `load-result.json` chấm REG, LOAD, PERF. `proof.json` ghi băm các tệp đầu vào và kết quả sàng lọc. `result.json` tổng hợp 19 mã, người nhận và quyết định cho lab.

Chỉ hiệu chuẩn lại khi chưa có so sánh nào trong nhóm và 6 đường A/A trượt. Lưu từng lần trong `interrupted/`. Nếu hạ tầng ngắt giữa chừng, giữ nguyên cả thư mục dở ngoài đường dẫn chấm, khắc phục nguyên nhân rồi chạy lại lệnh đo có `--resume`. Công cụ kiểm lại các nhóm đã hoàn chỉnh trước khi bỏ qua chúng. Kết quả trượt hợp lệ vẫn có hiệu lực. Mọi thay đổi SHA ứng viên, công thức, SQL, dữ liệu hoặc client cần một đợt mới.
