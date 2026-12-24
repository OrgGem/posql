# G7 · Kế hoạch đo hồi quy và tải

**Chưa chạy G7.** Các ngưỡng dưới đây là đề xuất kỹ thuật cho lab, cần khóa tại commit kế hoạch trước khi triển khai. [Ma trận G7](acceptance.md) dùng REG-07 để giữ hiệu năng Customers và LOAD-07 để đo [tác vụ hai bảng](workload.md). Không so tốc độ JOIN với phiên bản chưa hỗ trợ JOIN.

## Giữ đúng đối chứng

D dùng ba checkout sạch, build Release bằng Rust 1.95.0 với lockfile của từng bản. Client dùng .NET SDK 10.0.405 và Microsoft.Data.SqlClient 6.1.8. Ghi SHA đầy đủ, băm SHA-256, CPU, giới hạn cgroup, phiên bản PG 17, image digest, cấu hình TLS và mã công cụ. Tách binary đo khỏi bản có chẩn đoán. Mỗi đường dùng gateway mới. Chỉ một đường đo được chạy tại một thời điểm trên cùng máy.

| Đối tượng | Mã nguồn và vai trò |
|---|---|
| G5 | `316658d64fc55ce024c7e118ed583d2226f46cd1` cho bộ G6 nguyên bản |
| G6 | `22b6e86a3d5fd38b75696ad086e4bab64a502e25` cho phép đo cùng RPC và quay lui. Xác minh lại trước khi đo |
| G7 | Ứng viên sạch phát triển từ `595b5f3e5bb632aab562f35d388fe38b7233c269`. Chạy cùng binary ở hai cấu hình. Ghi riêng SHA kế hoạch và SHA ứng viên |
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

Dành một buổi riêng, cộng thời gian build, kiểm tra trước khi đo, mở kết nối, dọn phiên và lưu hồ sơ. CI khi push chỉ chạy kiểm tra nhanh. Bộ G7 dài dự kiến chạy thủ công trên máy ổn định hoặc runner có đủ thời gian. Công bố hết thời lượng ước tính, không coi một log im lặng là trạng thái hoàn thành.

## REG-07 · Hai câu hỏi khác nhau

1. **Mặc định có còn đạt G6 trên Customers không?** Dùng [quy trình G6](../g6/benchmark.md) với bản ứng viên G7 ở chế độ mặc định và G5 đã ghim. Dùng `tests/g6_lab.py` và `tests/g6_load.py` nguyên bản. Nhãn `g6` trong các tệp này chỉ vị trí ứng viên, phải tra `revision` để nhận diện G7. Giữ toàn bộ [ngưỡng G6](../g6/acceptance.md), cả 9 bộ ba và 12 cặp. Giữ TDS TLS, PG loopback NoTls trong phép đo lịch sử. Kiểm tra chức năng TLS hai chặng riêng.
2. **Bật sales-v2 có ảnh hưởng đến lượt đọc cũ không?** Dùng cùng RPC TOP tham số của G6 trên cả hai đường, cùng client, không gọi lệnh S, NOCOUNT mặc định OFF. Dùng PG có đủ bảng của L, chỉ đọc 2.501 Customers theo 11 trang. Cả hai gateway xác minh TLS hai chặng. Giữ cùng quyền, PG, client và dữ liệu giữa đối chứng G6/G6 và G6/G7. Kiểm 100 lượt duyệt hoàn chỉnh trở lên mỗi đường. Cả ba cặp hiệu chuẩn phải có p95 trong ±10%, ít nhất hai cặp trong ±5%. Nếu không ổn định thì kết luận chưa đủ bằng chứng.
3. Trên từng cặp G7/G6 cùng RPC, tỷ số p95 cả lượt ≤ 1,10 và lượt/giây ≥ 0,90. Mỗi cặp đều phải đạt. Ghi p99, thời gian đến hàng đầu, CPU/1.000 hàng và RSS. Không trừ hai phân vị để suy ra thời gian một công đoạn.

## LOAD-07 · Đọc đơn hàng đã nối

D và C đo qua PG trực tiếp và qua G7 `sales-v2` trên cùng tập L ổn định. PG trực tiếp dùng driver PostgreSQL và câu tham chiếu cố định, kết nối TLS xác minh CA như chặng PG của gateway. Đường PoSQL còn có TLS TDS. Đo ở 1 và 10 phiên, cỡ 256 và 1.000. Ghim một kết nối mỗi phiên, mỗi lúc chỉ có một yêu cầu. Mỗi bên đọc đủ hàng, kiểm từng giá trị, thứ tự, tên và kiểu theo hợp đồng của đường tương ứng.

- Một lượt bắt đầu trước K1, tiếp theo J1 và J2 tới hết trang rỗng. Tính tới khi đóng reader cuối. K1 phải trả 2.501, sau đó J trả đủ 2.501 khóa. Không gửi lệnh S hoặc probe trong cửa sổ đo. Đo riêng thời gian K1, từng trang kể cả rỗng và thời gian đến hàng đầu cho trang có dữ liệu.
- Với N lượt hợp lệ, đếm đúng `12 × N` hoặc `5 × N` yêu cầu và `2.502 × N` hàng trả về, gồm một hàng đếm mỗi lượt. Khi chấm, lấy chênh lệch bộ đếm trước và sau cửa sổ đo, loại lượt làm nóng. Ghi số phiên đỉnh, số lỗi, số từ chối và khóa sau dọn. Dùng cùng cách tính N ở cả client và gateway.
- Tối thiểu 100 lượt trọn vẹn mỗi đường. Không lỗi, không kết quả sai và không đọc dở. Độ trễ p95 của cả lượt qua PoSQL trừ p95 PG trực tiếp cùng cặp phải ≤ 10 ms nhân số yêu cầu của lượt, tương ứng 120 hoặc 50 ms. Đây là ngân sách đề nghị cho **toàn lượt**, lấy mốc 10 ms của LOAD-01 để lập dự toán. Không suy ra mỗi truy vấn đều đạt 10 ms. Số lượt/giây qua G7 không được dưới 20% PG trực tiếp trong từng cặp. Hai ngưỡng này cần duyệt ở D7.1 do chưa có đường JOIN lịch sử.
- Báo cáo p50, p95, p99 và số mẫu cho từng nhóm, hàng nghiệp vụ/giây, lượt/giây, CPU/1.000 hàng, đỉnh RSS. Chỉ coi p99 là chẩn đoán khi dưới 1.000 mẫu. Phân tích riêng thời gian K1, chi phí đổi statement K1 → J1 → J2 và dọn phiên. Đối chiếu EXPLAIN toàn cây cho từng mẫu trong lượt riêng. Không bật chẩn đoán khi chấm tốc độ.

## Công cụ và tính toàn vẹn

- **Hiện có.** Chạy [hồi quy từ README](../../README.md), gồm fmt, Clippy, unit/doc test, ca Rust chạy riêng, Python, SqlClient, G4, G5, G6, image, TLS và quay lui. Ghi rõ checkout và lệnh từng bước. Không sửa bộ chấm hay lịch cũ để tiếp nhận JOIN.
- **Cần tạo.** D lập `tests/g7_lab.py`, `tests/g7_load.py`, `tests/test_g7.py`, client trong `tests/clients/dotnet` và workflow thủ công `.github/workflows/g7.yml`. Chế độ dự kiến gồm `probe` để đếm prepare, `quick` để thử công cụ, `calibrate`, `compat` và `sales` để chấm. C phụ trách đối chứng PG trực tiếp. Các tên này là đầu ra kế hoạch.
- **Chấm điểm.** D kiểm ngưỡng chính xác trước khi làm tròn, dữ liệu thiếu, đường lặp hoặc sai thứ tự, mẫu số 0, chỉ số không hữu hạn, thiếu trang rỗng, sai tổng hàng, SHA hoặc băm không khớp, thiếu mẫu và chạy dở. Cặp có vi phạm thực vẫn lưu là không đạt. Không loại lượt chậm. Khi gián đoạn, lưu bản dở và chạy lại toàn bộ tổ hợp bị ảnh hưởng với cùng cấu hình, hiệu chuẩn hợp lệ và mã băm. Nếu thay binary, đo lại đầy đủ.
- **Hồ sơ.** Tạo mới `docs/evidence/g7/<sha>/<run-id>/` khi triển khai. Tách thư mục `legacy`, `calibration`, `compat`, `sales`. Lưu manifest, kết quả chức năng, log đã lọc, `trials.jsonl`, `result.json` và quyết định. Ghi `progress.json` nguyên tử mỗi 30 giây, khi đổi đường và khi dừng. Gồm mã bài, đường hiện tại/tổng, số phiên, pha, thời gian đã chạy và thời gian dự kiến còn lại. Không ghi mật khẩu, chuỗi kết nối, SQL thô, bind, nội dung hàng hoặc LOGIN7.
