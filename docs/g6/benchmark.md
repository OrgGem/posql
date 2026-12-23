# G6 · Chạy lại trên Linux

Dùng PostgreSQL 17 tạm, Microsoft.Data.SqlClient 6.1.8, .NET 10.0.405 và Rust 1.95.0. Giữ môi trường cô lập. Cần Docker cục bộ và các [phụ thuộc của bộ hồi quy](../../README.md). Không dùng kết nối của ứng dụng. Các script tự tạo CA, role và mật khẩu một lần. Các biến môi trường của người dùng cần tách khỏi lab.

## Hai bản cố định và một client

Từ gốc repo, chọn thư mục trống bên ngoài cây mã. Hai bản dùng chung client của ứng viên. Ghi lại đường dẫn in ở đầu lượt và giữ nguyên binary tới khi hoàn tất. Nếu đã dùng một thư mục kết quả, tạo thư mục mới để chạy lại.

```bash
set -eu
run=$(mktemp -d)
echo "$run"
base=316658d64fc55ce024c7e118ed583d2226f46cd1
candidate=22b6e86a3d5fd38b75696ad086e4bab64a502e25
git worktree add --detach "$run/base" "$base"
git worktree add --detach "$run/candidate" "$candidate"
test "$(git -C "$run/base" rev-parse HEAD)" = "$base"
test "$(git -C "$run/candidate" rev-parse HEAD)" = "$candidate"
(cd "$run/base" && CARGO_TARGET_DIR="$run/base/target" cargo build --release --locked --bin posql-server)
g5="$run/base/target/release/posql-server"
cd "$run/candidate"
export CARGO_TARGET_DIR="$run/candidate/target"
cargo build --release --locked --bin posql-server --example pg_load
dotnet restore --locked-mode tests/clients/dotnet
dotnet build --no-restore tests/clients/dotnet
dotnet build --no-restore -c Release tests/clients/dotnet
python3 -m unittest discover -s tests
python3 -u tests/g6_lab.py --g5 "$g5" --out "$run/lab.json"
python3 -u tests/g6_load.py probe --g5 "$g5" --out "$run/probe"
python3 -u tests/g6_load.py quick --g5 "$g5" --out "$run/quick"
```

- [g6_lab.py](../../tests/g6_lab.py) gọi [g6_pg.py](../../tests/g6_pg.py) trên PG tạm rồi dùng một PG tạm khác, hai binary, hai chứng chỉ TDS, hai role và hai cổng loopback để đối chiếu các trang qua SqlClient và diễn tập BACK-06. Cả hai chặng đều dùng TLS. Chế độ cấu hình kiểm tra TLS bắt buộc chạy trong lab. Staging thật vẫn để mở.
- [Pages.cs](../../tests/clients/dotnet/Pages.cs) xác minh từng giá trị và schema tới cuối reader. [PageChecks.cs](../../tests/clients/dotnet/PageChecks.cs) kiểm tra lỗi, bind và cờ phiên. [g4.py](../../tests/g4.py) chạy riêng CAN-04 và CAN-06 với PG thật và TLS. Xem [quy trình G5](../g5/benchmark.md) để chạy lại phép đo từng công đoạn và đối chứng lịch sử với G4.
- [g6_load.py](../../tests/g6_load.py) dùng lại phép đo từng đường G5 trong REG-06. Chế độ `quick` kiểm tra một lượt ba đường tại 1, 5 và 10 phiên. Chế độ `probe` kiểm tra cỡ 256 và 1.000 với chẩn đoán bật trên một phiên. Chỉ dùng để kiểm chứng bộ đo. Không tính hai chế độ này vào quyết định về tốc độ.

## Phép đo dài

Chạy tuần tự trên cùng máy, không chạy build hoặc tác vụ tải khác cùng lúc. Ba bước cần tối thiểu 199 phút 30 giây, cộng thời gian tạo container, kết nối và ghi dữ liệu. Có thể chạy [workflow G6 thủ công](../../.github/workflows/g6.yml) trên bản có mã G6. Workflow tạo báo cáo riêng và giữ mã thoát nếu có bước không đạt.

```bash
python3 -u tests/g6_load.py calibrate --g5 "$g5" --out "$run/calibration"
```

Chỉ bắt đầu đo khi đối chứng G5/G5 đạt [độ ổn định](acceptance.md). Khi phải kiểm tra lại, giữ toàn bộ kết quả và ghi nguyên nhân từng lần. Dùng cùng thư mục hiệu chuẩn cho hai bài dưới. Mỗi lệnh trả mã lỗi nếu vượt ngưỡng hoặc gặp lỗi thực thi. Chạy riêng hai lệnh để vẫn thu được bài còn lại khi một bài vượt ngưỡng.

```bash
python3 -u tests/g6_load.py reg --g5 "$g5" --calibration "$run/calibration" --out "$run/reg"
```

```bash
python3 -u tests/g6_load.py pages --g5 "$g5" --calibration "$run/calibration" --out "$run/pages"
```

Trong phép đo dài, TDS bật TLS, chặng PG ở loopback theo cùng cấu hình G5, tắt chẩn đoán. Mỗi phiên chỉ có một yêu cầu đang chạy. Chờ tất cả client làm nóng xong, tính đến lúc hoàn tất tác vụ cuối cùng, không tính thời gian ghi báo cáo. Phân vị lấy theo thứ hạng làm tròn lên trên tất cả mẫu của từng đường. Tốc độ dùng số mẫu chia thời gian đo thực, gồm phần thực hiện nốt lượt cuối.

| Tệp | Cách đọc |
|---|---|
| `manifest.json` | Hai SHA, SHA của tiêu chí, băm các binary và client, cấu hình, lịch và đối chứng |
| `progress.json` | Trạng thái ghi nguyên tử, cập nhật khoảng 30 giây khi đo, số đường xong, giờ dự kiến UTC |
| `trials.jsonl` | Một dòng mỗi đường. REG dùng `large` cho 256 hàng, `first` cho hàng đầu và `tail` cho phần còn lại. LOAD dùng `walk` cho cả lượt, `page0` cho trang đầu và `first0` cho hàng đầu trang đó. Trang rỗng không có hàng đầu |
| `result.json` | Tỷ số G6/G5 từng cặp, số cặp ổn định khi hiệu chuẩn và từng ngưỡng không đạt |

Đếm truy vấn và hàng tại gateway trước, sau cửa sổ đo. Với N lượt duyệt hoàn tất, kỳ vọng N × 2.501 hàng và N × 11 hoặc N × 4 lệnh. Ghi số lần prepare qua chẩn đoán riêng để tránh làm thay đổi số liệu chấm. [test_g6.py](../../tests/test_g6.py) kiểm tra bộ chấm bằng số liệu tổng hợp, kể cả ranh giới chính xác, dữ liệu sai và lượt bị gián đoạn.
