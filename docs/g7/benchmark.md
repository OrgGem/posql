# G7 · Kế hoạch đo hồi quy và tải

**Quy trình đã dùng trong lab.** Khóa ngưỡng tại `7e0c527` trước khi ghép. [Ma trận G7](acceptance.md) dùng REG-07 để kiểm tra Customers và LOAD-07 để đo [tác vụ hai bảng](workload.md). Xem [kết quả](results.md) trên ứng viên `f31d5a7`.

## Giữ đúng đối chứng

Khi tái hiện, dùng ba checkout sạch, build Release bằng Rust 1.95.0 với lockfile của từng bản. Lần đo ngày 24-12 dùng lại hai binary đối chứng có SHA-256 trùng hồ sơ G6. Client dùng .NET SDK 10.0.405 và Microsoft.Data.SqlClient 6.1.8. Ghi SHA đầy đủ, băm SHA-256, CPU, giới hạn cgroup, phiên bản PG 17, image digest, cấu hình TLS và mã công cụ. Tách binary đo khỏi bản có chẩn đoán. Mỗi đường dùng gateway mới. Chỉ một đường đo được chạy tại một thời điểm trên cùng máy.

| Đối tượng | Mã nguồn và vai trò |
|---|---|
| G5 | `316658d64fc55ce024c7e118ed583d2226f46cd1` cho bộ G6 nguyên bản |
| G6 | `22b6e86a3d5fd38b75696ad086e4bab64a502e25` cho phép đo cùng RPC và quay lui. Xác minh lại trước khi đo |
| G7 | Ứng viên `f31d5a7` phát triển từ `595b5f3e5bb632aab562f35d388fe38b7233c269`. Chạy cùng binary ở hai cấu hình. Ghi riêng SHA kế hoạch và SHA ứng viên |
| PG trực tiếp | Cùng cơ sở dữ liệu tạm, quyền SELECT, thứ tự, dữ liệu và cách kiểm kết quả với PoSQL. Không dùng kết quả PG do compiler sinh làm kỳ vọng duy nhất |

Bản `595b5f3` chưa được chấm dài. Nếu chọn nó thay cho G6, phải lập lại hồ sơ G6 với đầy đủ hồi quy và hai bài đo, rồi chốt lại đối chứng trước khi thử G7. Không thay nhãn trên kết quả cũ.

## Lịch đo

Một đường là một lần đo một phương thức truy cập ở một cấu hình. Mỗi cặp gồm hai đường đo liên tiếp, trừ các bộ ba của REG-06. Đổi thứ tự hai đường theo lượt A/B, B/A, A/B. Với LOAD-07 đảo cả thứ tự bắt đầu giữa hai tổ hợp kế tiếp. Với lịch kế thừa G6, giữ nguyên thứ tự trong bộ chạy G6 đã khóa. Mỗi lượt dùng đồng hồ đơn điệu, tách mẫu làm nóng, khởi động đồng bộ các phiên rồi để lượt đã bắt đầu chạy đến hết.

| Nhóm | Khối lượng | Làm nóng + đo mỗi đường | Thời lượng tối thiểu |
|---|---|---|---:|
| REG-07 · Giữ bộ G6 | 6 đường G5/G5, 27 đường REG-06, 24 đường LOAD-06 | Lần lượt 15 + 60, 60 + 300, 15 + 60 giây | 199 phút 30 giây |
| REG-07 · Kiểm độ nhiễu | G6/G6 ở 10 phiên, cỡ 256, 3 cặp | 15 + 60 giây | 7 phút 30 giây |
| REG-07 · Cùng RPC | G6/G7 ở 10 phiên, cỡ 256, 3 cặp | 15 + 60 giây | 7 phút 30 giây |
| LOAD-07 · Hai bảng | 2 cỡ × 2 mức phiên × 3 lượt × 2 đường | 15 + 60 giây | 30 phút |
| Tổng | 69 đường hồi quy và 24 đường hai bảng | 93 đường nối tiếp | 244 phút 30 giây |

Dành một buổi riêng, cộng thời gian build, kiểm tra trước khi đo, mở kết nối, dọn phiên và lưu hồ sơ. CI khi push chỉ chạy kiểm tra nhanh. Bộ G7 dài chạy thủ công trên máy ổn định hoặc runner có đủ thời gian. Công bố hết thời lượng ước tính, không coi một log im lặng là trạng thái hoàn thành.

## REG-07 · Hai câu hỏi khác nhau

1. **Mặc định có còn đạt G6 trên Customers không?** Dùng [quy trình G6](../g6/benchmark.md) với bản ứng viên G7 ở chế độ mặc định và G5 đã ghim. Dùng `tests/g6_lab.py` và `tests/g6_load.py` nguyên bản. Nhãn `g6` trong các tệp này chỉ vị trí ứng viên, phải tra `revision` để nhận diện G7. Giữ toàn bộ [ngưỡng G6](../g6/acceptance.md), cả 9 bộ ba và 12 cặp. Giữ TDS TLS, PG loopback NoTls trong phép đo lịch sử. Kiểm tra chức năng TLS hai chặng riêng.
2. **Bật sales-v2 có ảnh hưởng đến lượt đọc cũ không?** Dùng cùng RPC TOP tham số của G6 trên cả hai đường, cùng client, không gọi lệnh S, NOCOUNT mặc định OFF. Dùng PG có đủ bảng của L, chỉ đọc 2.501 Customers theo 11 trang. Cả hai gateway xác minh TLS hai chặng. Giữ cùng quyền, PG, client và dữ liệu giữa đối chứng G6/G6 và G6/G7. Kiểm 100 lượt duyệt hoàn chỉnh trở lên mỗi đường. Cả ba cặp hiệu chuẩn phải có p95 trong ±10%, ít nhất hai cặp trong ±5%. Nếu không ổn định thì kết luận chưa đủ bằng chứng.
3. Trên từng cặp G7/G6 cùng RPC, tỷ số p95 cả lượt ≤ 1,10 và lượt/giây ≥ 0,90. Mỗi cặp đều phải đạt. Ghi p99, thời gian đến hàng đầu, CPU/1.000 hàng và RSS. Không trừ hai phân vị để suy ra thời gian một công đoạn.

## LOAD-07 · Đọc đơn hàng đã nối

D và C đo qua PG trực tiếp và qua G7 `sales-v2` trên cùng tập L ổn định. PG trực tiếp dùng driver PostgreSQL và câu tham chiếu cố định, kết nối TLS xác minh CA như chặng PG của gateway. Đường PoSQL còn có TLS TDS. Đo ở 1 và 10 phiên, cỡ 256 và 1.000. Ghim một kết nối mỗi phiên, mỗi lúc chỉ có một yêu cầu. Mỗi bên đọc đủ hàng, kiểm từng giá trị, thứ tự, tên và kiểu theo hợp đồng của đường tương ứng.

- Một lượt bắt đầu trước K1, tiếp theo J1 và J2 tới hết trang rỗng. Tính tới khi đóng reader cuối. K1 phải trả 2.501, sau đó J trả đủ 2.501 khóa. Không gửi lệnh S hoặc probe trong cửa sổ đo. Đo riêng thời gian K1, từng trang kể cả rỗng và thời gian đến hàng đầu cho trang có dữ liệu.
- Với N lượt hợp lệ, đếm đúng `12 × N` hoặc `5 × N` yêu cầu và `2.502 × N` hàng trả về, gồm một hàng đếm mỗi lượt. Khi chấm, lấy chênh lệch bộ đếm trước và sau cửa sổ đo, loại lượt làm nóng. Ghi số phiên đỉnh, số lỗi, số từ chối và khóa sau dọn. Dùng cùng cách tính N ở cả client và gateway.
- Tối thiểu 100 lượt trọn vẹn mỗi đường. Không lỗi, không kết quả sai và không đọc dở. Độ trễ p95 của cả lượt qua PoSQL trừ p95 PG trực tiếp cùng cặp phải ≤ 10 ms nhân số yêu cầu của lượt, tương ứng 120 hoặc 50 ms. Đây là ngân sách cho **toàn lượt**, lấy mốc 10 ms của LOAD-01 để lập dự toán. Không suy ra mỗi truy vấn đều đạt 10 ms. Số lượt/giây qua G7 không được dưới 20% PG trực tiếp trong từng cặp. D7.1 giữ cả hai ngưỡng của kế hoạch. Chưa có đường JOIN lịch sử.
- Báo cáo p50, p95, p99 và số mẫu cho từng nhóm, hàng nghiệp vụ/giây, lượt/giây, CPU/1.000 hàng, đỉnh RSS. Chỉ coi p99 là chẩn đoán khi dưới 1.000 mẫu. Phân tích riêng thời gian K1, chi phí đổi statement K1 → J1 → J2 và dọn phiên. Đối chiếu EXPLAIN toàn cây cho từng mẫu trong lượt riêng. Không bật chẩn đoán khi chấm tốc độ.

## Công cụ và tính toàn vẹn

- **Hiện có.** Chạy [hồi quy từ README](../../README.md), gồm fmt, Clippy, unit/doc test, ca Rust chạy riêng, Python, SqlClient, G4, G5, G6, image, TLS và quay lui. Ghi rõ checkout và lệnh từng bước. Không sửa bộ chấm hay lịch cũ để tiếp nhận JOIN.
- **Công cụ G7.** [Lab](../../tests/g7_lab.py) ghép [PostgreSQL](../../tests/g7_pg.py), [thử ghi dở](../../tests/g7_stall.py) và [SqlClient](../../tests/clients/dotnet/Sales.cs). [Bộ đo](../../tests/g7_load.py) dùng [đối chứng Rust](../../crates/posql-postgres/examples/sales_load.rs). [Unit test](../../tests/test_g7.py) kiểm bộ chấm. [Workflow thủ công](../../.github/workflows/g7.yml) dựng ba checkout và lưu artifact cho từng lần chạy. [CI thường](../../.github/workflows/gateway.yml) chỉ thử ngắn và kiểm hai cấu hình trên image.
- **Chấm điểm.** D kiểm ngưỡng chính xác trước khi làm tròn, dữ liệu thiếu, đường lặp hoặc sai thứ tự, mẫu số 0, chỉ số không hữu hạn, thiếu trang rỗng, sai tổng hàng, SHA hoặc băm không khớp, thiếu mẫu và chạy dở. Cặp có vi phạm thực vẫn lưu là không đạt. Không loại lượt chậm. Khi gián đoạn, lưu bản dở và chạy lại toàn bộ tổ hợp bị ảnh hưởng với cùng cấu hình, hiệu chuẩn hợp lệ và mã băm. Nếu thay binary, đo lại đầy đủ.
- **Hồ sơ.** Sau khi đo xong, chép bằng chứng đã lọc vào `docs/evidence/g7/<sha>/<run-id>/`. Tách thư mục `legacy`, `calibration`, `compat`, `sales`. Lưu manifest, kết quả chức năng, log đã lọc, `trials.jsonl`, `result.json` và quyết định. Ghi `progress.json` nguyên tử mỗi 30 giây, khi đổi đường và khi dừng. Gồm mã bài, đường hiện tại/tổng, số phiên, pha, thời gian đã chạy và thời gian dự kiến còn lại. Không ghi mật khẩu, chuỗi kết nối, SQL thô, bind, nội dung hàng hoặc LOGIN7.

## Đo riêng bốn tình huống có độ trễ cao

Dùng [bộ chẩn đoán](../../tests/g7_diagnose.py) sau khi build và trước khi chấm. So với [G7 ban đầu](results-519a6cc.md), lần lượt thử đọc 256 hàng ở một phiên, phân trang Customers và đọc đơn với trang 1.000 ở mười phiên. Thử thêm phân trang Customers cỡ 256 ở một phiên theo [lượt không đạt của a839330](results-a839330.md). Mỗi đường làm nóng 8 giây rồi đo 15 giây, bật `POSQL_PROFILE=1`. Giữ riêng p50, p95, p99 theo công đoạn và số hàng. Thống kê compile theo yêu cầu, không ghép các sự kiện đồng thời theo thứ tự ghi log. Đối chiếu tổng yêu cầu, hàng và phiên sau khi dọn. Bộ đếm CPU cgroup bao gồm cả client và các tiến trình khác trong nhóm.

Trong bản tối ưu, `lock_us` bao gồm BEGIN và LOCK. `begin_us` bằng 0 do không có lần đợi tách riêng. `catalog_us` đo phần còn chờ sau batch. Không cộng các phân vị để suy ra tổng thời gian. Chỉ dùng phiên bản cũ tại đây. Giữ nguyên G5, G6 và PG trực tiếp làm đối chứng của 93 đường.

## Cách tái hiện trên máy riêng

Dùng Linux, Docker, PostgreSQL 17 tạm, OpenSSL, Python ≥ 3.10 và các phiên bản Rust, .NET nêu trên. Bắt đầu ở gốc repo có đủ ba commit chấm và bản G7 cũ nếu chạy chẩn đoán. Không dùng thư mục build chung giữa các phiên bản. Dùng image PostgreSQL theo digest trong [workflow](../../.github/workflows/g7.yml), gắn nhãn cục bộ `postgres:17-bookworm`. Các script không lấy địa chỉ hay mật khẩu PostgreSQL của người chạy. `POSQL_MODE=staging` trong lab chỉ bật xác minh TLS hai chặng tới loopback.

```bash
set -euo pipefail
unset CARGO_TARGET_DIR
lab=$(mktemp -d)
git worktree add --detach "$lab/g5" 316658d64fc55ce024c7e118ed583d2226f46cd1
git worktree add --detach "$lab/g6" 22b6e86a3d5fd38b75696ad086e4bab64a502e25
git worktree add --detach "$lab/g7" f31d5a7104647da5bb353f3414889f4907f4f028
for rev in g5 g6; do
  (cd "$lab/$rev" && cargo build --release --locked --bin posql-server)
done
cd "$lab/g7"
g5="$lab/g5/target/release/posql-server"
g6="$lab/g6/target/release/posql-server"
out="$lab/reports"
mkdir -p "$out/legacy"
cargo build --release --locked --bin posql-server --example pg_load --example sales_load
dotnet restore --locked-mode tests/clients/dotnet
dotnet build --no-restore tests/clients/dotnet
dotnet build --no-restore -c Release tests/clients/dotnet

# Chẩn đoán trước lịch đo, không dùng để chấm
git worktree add --detach "$lab/g7-first" 519a6ccbce3e625506e9ee5c65553840c6f17b3b
(cd "$lab/g7-first" && cargo build --release --locked --bin posql-server)
python3 tests/g7_diagnose.py --baseline "$lab/g7-first/target/release/posql-server" --out "$out/diagnose.json"
python3 -m unittest discover -s tests
python3 tests/g6_lab.py --g5 "$g5" --out "$out/legacy/lab.json"
python3 tests/g7_lab.py --g6 "$g6" --out "$out/lab.json"
python3 tests/g6_load.py probe --g5 "$g5" --out "$out/legacy/probe"
python3 tests/g7_load.py probe --g6 "$g6" --out "$out/probe"
python3 tests/g7_load.py quick --g6 "$g6" --out "$out/quick"
test -z "$(git status --porcelain)"
```

Chạy cả [hồi quy](../../README.md) và [kiểm tra image](../../deploy/README.md) trước khi chấm. `probe` chỉ đo số lần chuẩn bị statement trên một phiên. `quick` xác minh đường chạy và bộ đếm, không chấm ngưỡng. Giữ nguyên các biến shell và thư mục mới cho phần dài.

```bash
python3 -u tests/g6_load.py calibrate --g5 "$g5" --out "$out/legacy/calibration"
python3 -u tests/g6_load.py reg --g5 "$g5" --calibration "$out/legacy/calibration" --out "$out/legacy/reg"
python3 -u tests/g6_load.py pages --g5 "$g5" --calibration "$out/legacy/calibration" --out "$out/legacy/pages"
python3 -u tests/g7_load.py calibrate --g6 "$g6" --out "$out/calibration"
python3 -u tests/g7_load.py compat --g6 "$g6" --calibration "$out/calibration" --out "$out/compat"
python3 -u tests/g7_load.py sales --g6 "$g6" --calibration "$out/calibration" --out "$out/sales"
```

Mỗi lệnh cần thư mục đích chưa tồn tại. Chỉ dùng hiệu chuẩn có `passed=true` và cùng SHA, băm, công cụ, cấu hình. Với kết quả chưa đạt, giữ nguyên thư mục và xem `violations`. Có thể tiếp tục các bài độc lập với hiệu chuẩn hợp lệ. Theo dõi `progress.json` của từng bài và `trials.jsonl` sau mỗi đường. Không sửa checkout hoặc rebuild binary trong khi đo.

## Đọc dữ liệu đo

- `walk` tính thời gian cả lượt, `count` là K1. `page0` là J1, `page1` trở đi là J2. Trang rỗng cuối không có `firstN`. Các phân vị tính theo ms, thời gian CPU theo giây, RSS theo KiB.
- Với G7, CPU và RSS thuộc gateway trên đường TDS và thuộc chương trình Rust `sales_load` ở đường trực tiếp. Hai số này không bao gồm tiến trình PostgreSQL. Tốc độ hàng nghiệp vụ bỏ qua hàng K1, còn `verified_rows` gồm cả K1. Trong đường `compat` không có K1.
- Mỗi phiên trực tiếp chuẩn bị trước K1/J1/J2. Gateway giữ một SELECT nên chuẩn bị lại K1, J1, J2 đầu và chỉ dùng lại các J2 sau đó. Số liệu chẩn đoán về prepare thuộc lần chạy riêng. G6/G6 dùng nhãn `g6_a`, `g6_b` trên cùng binary G6. Khi đọc `legacy`, tra `revision` vì công cụ G6 giữ tên vị trí ứng viên là `g6`.
