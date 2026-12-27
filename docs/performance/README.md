# BENCH-94 · Hướng dẫn thực hành

[BENCH-96](../g9.6/performance.md) là lịch đề xuất của G9.6. Chỉ chạy tiền kiểm dữ liệu và đếm lịch trên nhánh kế hoạch. CLI G9.5 chưa nhận `g96:`.

Để chạy BENCH-95 cho G9.5, xem [lịch riêng](../g9.5/performance.md), [quy trình](../g9.5/runbook.md) và [kết quả](../g9.5/results.md#bench-95). Giữ nguyên hồ sơ BENCH-94 khi so sánh.

Bộ đo chạy trong lab Linux với Rust 1.95, OpenSSL, Docker, PostgreSQL 17.12, .NET 10, Node 24 và Python 3.11+. [Phương pháp](../g9.4/performance.md) và [TOML chạy thực tế](../../tests/performance/workloads/g94.toml) tách riêng với 207 đường PERF-08 đang hoãn. Không dùng tài khoản, địa chỉ hoặc dữ liệu staging. Chạy từ gốc checkout và dùng thư mục kết quả riêng ngoài Git.

## Cách tổ chức

- [CLI Rust](../../crates/posql-bench/src/main.rs) chọn lịch, điều phối tiến trình, khóa nhóm, kiểm kết quả và tính phân vị. Nó chỉ dùng lệnh tường minh, không nằm trong image gateway.
- [Tham chiếu Rust](../../crates/posql-bench/src/postgres.rs) thực thi SELECT tham số hóa qua TLS. [Cầu nối lab](../../tests/performance/lab.py) dùng lại hạ tầng PG tạm và khởi chạy ba client ngoài tiến trình. Mỗi worker giữ cùng kết nối qua tiền kiểm, làm nóng và đo. Không bật profiling trong cửa sổ tính điểm.
- Lịch, dữ liệu chuẩn, client, hàm băm, môi trường máy và phiên bản binary đi cùng từng lần chạy. Mỗi lượt xác nhận số hàng, giá trị, thứ tự hoặc đa tập, số lệnh, phiên TLS, khóa và trạng thái sau dọn. Khi so A/B, mọi lượt của một ca dùng chung giá trị đối chứng, cỡ dữ liệu và kiểu bind.

## Chạy

Dùng đường dẫn tuyệt đối cho `out` và `bin`. S6 dùng tập CPU 0–4 và hai lệnh build riêng để giữ CLI và bản server đã qua bộ hồi quy cùng các example. Cài client từ lockfile như dưới đây. Không chạy song song nhiều profile. Giữ đủ chỗ cho lớp Docker VFS và PG tạm. Nếu máy không có CPU 0–4, chọn tập CPU khả dụng trước khi bắt đầu và giữ nguyên khi tiếp tục.

```bash
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1
out=$(mktemp -d)
orm=tests/clients/orm
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
cargo build --locked --release --bin posql-server --bin posql-bench
cargo build --locked --release --bin posql-server --example pg_load --example sales_load --example compiler_sql --example response_bench
bin="$PWD/target/release/posql-bench"
"$bin" plan regression 0 > "$out/schedule.json"
```

Tạo `$out/binaries.json` dưới dạng object JSON. Mỗi khóa có hai trường `path` trỏ đến bản Release đã giữ riêng và `revision` là Git SHA đầy đủ 40 ký tự. Lấy hash từ manifest đã xác minh. Giữ nguyên binary giữa các lượt, kể cả khi build lại cho cùng một commit. CLI kiểm trực tiếp SHA-256 của G9.3, kiểm dạng SHA và băm các file còn lại. Người chạy cần kiểm nguồn gốc các binary do mình cấp.

| Khóa | Commit đầu tiên dùng làm mốc | Phạm vi |
|---|---|---|
| `v3` | `b439cd317a5bc35feec65fae0b802e215885a976` | R06v3, R12v3 |
| `S0` | `cd253ed70b651150d46623b4dbd686853cc9e361` | R12v4 |
| `S1` | `fc84c339a6fa40f7d545a2795a29b1ad50b53bc6` | R15–R18 |
| `S2` | `38ce0791a9ae6cb11a224ee5aad4254f5e04dcef` | R19–R20 |
| `S3` | `703adaad8e8e5e49872cbee240318be842b2e651` | R21–R22 |
| `S4` | `5f7dacf972a0148162cb5bfebe22ea231b67b14b` | R23–R26 |
| `B` | SHA ứng viên sạch, đúng với binary đã kiểm chức năng | Tất cả ca đang đo |

```bash
for profile in quick regression full; do
  taskset -c 0-4 "$bin" run "$profile" 6 "$out/binaries.json" "$out/$profile" || break
  "$bin" verify "$out/$profile" || break
done
```

S0–S4 dùng `quick` và `regression` với số bước tương ứng. Chỉ chạy `full` trên S6 sau khi kiểm chức năng. Không đổi kích thước, thời lượng, thứ tự hoặc số phiên để làm đẹp số liệu. Thiếu mốc thì ghi bị chặn. Nếu thay đổi workload, phải quản lý phiên bản và đo đường cơ sở riêng.

## Theo dõi, dừng và xác minh

Đọc `progress.json` khi đang chạy. `utc` là thời gian Unix. `done` là số lượt xong, `remaining_measure_s` tính thời gian làm nóng và đo còn lại, chưa gồm khởi tạo hoặc dọn. Muốn tạm ngừng, tạo file trống `pause` trong thư mục đang chạy. Sau khi tiến trình thoát, đổi tên file đó và dùng `resume` thay cho `run` với cùng tham số, CPU và binary. Ví dụ, nếu tạm ngừng `regression` thì chạy như sau.

```bash
mv "$out/regression/pause" "$out/regression/pause.used"
taskset -c 0-4 "$bin" resume regression 6 "$out/binaries.json" "$out/regression"
"$bin" verify "$out/regression"
```

Một nhóm chỉ có thể dùng lại khi toàn bộ lượt đã được kiểm, dữ liệu và manifest còn nguyên. Nhóm dở chạy lại từ đầu, gồm hiệu chuẩn. Giữ lần dừng trong `attempts.json` và `failure-*.json`. Không sửa thư mục đã hoàn thành. `verify` tái lập lịch và tính lại báo cáo từ mẫu thô, không cần Docker, binary A/B hoặc kết nối mạng. Các hash phục vụ đối chiếu thay đổi, không chứng minh danh tính người tạo báo cáo.

## Đọc số liệu

Mỗi dòng `samples.jsonl` ứng với một bước. `setup_ms` tính từ khởi chạy worker đến khi tất cả các phiên đã hoàn tất lần đọc đầu. `cold_us` tách thời gian truy vấn đầu từng phiên. `samples_us` ghi đến khi hoàn tất truy vấn. `first_us` chỉ có với Dapper và Tedious khi quan sát được hàng đầu. EF Core dùng `ToListAsync` và PG dùng `query` nên không gán thời điểm hàng đầu. `elapsed_us` tính cả việc kiểm dữ liệu trong vòng lặp và lệnh cuối. PG chuẩn bị statement trước khi đo lần đọc đầu và dừng đồng hồ truy vấn ở `query` trước khi kiểm giá trị. `cpu_us` và `rss_kib` đo gateway hoặc worker Rust ở phía PG trực tiếp. `cleanup_us` là thời gian đợi dọn còn lại sau khi worker trả mẫu rồi thoát. Các phép đo S0–S4 ban đầu chỉ có thời gian toàn lệnh và pha khởi tạo chung. S5 thêm hai đồng hồ và băm dữ liệu thực theo khóa chính.

Trong `summary.json` tra `cells` bằng mã, client và số phiên. `median_r_t` là trung vị theo từng chỉ số của ba cặp. Tỷ lệ đầu so p95 B/A, tỷ lệ sau so truy vấn/giây B/A. `diagnostic`, `initial` và `inconclusive` không phải kết luận đạt hồi quy. Chỉ so khi nhóm được hiệu chuẩn và mỗi phía từng cặp đủ 100 mẫu. Khi gặp `warning`, lưu nhóm, đối chiếu chẩn đoán riêng và giao người phụ trách, không bỏ lượt trượt. Xem [ngưỡng và cách đọc](../g9.4/performance.md#quyết-định-khi-ghép).
