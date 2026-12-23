# G5 · Nghiệm thu hiệu năng và quay lui

**Áp dụng trong lab Customers.** Phiên bản tiêu chí được chốt tại [af49a02](https://github.com/OrgGem/posql/commit/af49a02eeac48136142840b63aea912c981af86d) và ghi trong manifest trước khi đo. Nếu cần đổi ngưỡng, nêu lý do, giữ số liệu cũ và đánh giá lại cả hai bản theo cùng tiêu chí. Phần [staging G4](../g4/acceptance.md) vẫn mở.

[Kết quả G5](results.md) ghi bằng chứng từng mã và giới hạn của lần đo ngày 23-12-2026.

## Cách xét từng lượt

Ghép G4 và G5 theo cùng mức phiên và số lượt trong [bộ đo ba đường](benchmark.md). Với cùng chỉ số X, đặt `R = X(G5) / X(G4)`. Ví dụ p95 giảm từ 20 ms xuống 16 ms cho R = 0,80. So sánh giá trị gốc trước khi làm tròn. Chỉ số thiếu, mẫu số bằng 0, dữ liệu khác nhau hoặc chạy sai cấu hình đều khiến lượt không đủ điều kiện.

| Mã | Người kiểm tra | Điều kiện đạt |
|---|---|---|
| BASE-05 | D + B | Hai vị trí cùng chạy G4 qua phép kiểm chứng độ nhiễu. Ghi đủ 27 lần chạy dài, 3 lượt cho từng mức 1, 5, 10 phiên. Mỗi đường có ít nhất 10.000 mẫu thành công mỗi loại truy vấn trong mỗi lượt |
| ROW-05 | B + D | Đúng tên, thứ tự, kiểu, NULL, giá trị và token kết thúc. Kiểm tra bảng 0/1/16/256/1.000 hàng, 1.001 hàng báo lỗi muộn 50002. TOP (1000) chỉ trả đúng 1.000 hàng có thứ tự. Giữ bốn biến thể APP-04 và các ca từ chối SQL-04, không thực thi câu bị chặn |
| PLAN-05 | B + C | Giữ bind có kiểu, bind lặp, đảo thứ tự, NULL, alias, thứ tự NULL và phạm vi ONLY. Đổi giá trị giữa hai lần đọc được dữ liệu mới. Thay kiểu, khóa, quyền, phiên bản mapping hay thay bảng phải được kiểm tra lại ngay, kể cả tập rỗng và phiên đã làm nóng |
| TDS-05 | A + B | Byte, metadata, số hàng, cờ EOM, DONE và chuỗi trả về RPC khớp. Hàng đầu gửi ngay. Thử biên gói, NULL, 50 đơn vị mã UTF-16, 25 và 26 ký tự ngoài BMP. Không lộ hàng hỏng, không báo thành công sau lỗi |
| CAN-05 | A + C | Giữ CAN-04. Với TLS hợp lệ, cả ATTENTION và mất kết nối khi ghi bị chặn và PG chờ khóa phải dọn phiên trong dưới 3 giây. Phiên còn lại đọc được. Không ghép ACK vào gói dở, không để lệnh mồ côi. Thử lại TLS sai theo PG-TLS-04 riêng |
| PERF-05 | D | Tại 10 phiên, p95 đọc hết 256 hàng có R ≤ 0,80 ở ít nhất 2/3 lượt. Cả 9 lượt tại 1, 5 và 10 phiên đều phải có R ≤ 1,05. Đo ở SqlClient đến hết reader |
| TAIL-05 | D + A | Từng lượt, p95 đến hàng đầu và p99 đọc hết 256 hàng có R ≤ 1,10. Giữ LOAD-01 ở mọi lượt với p95 truy vấn nhỏ qua G5 trừ trực tiếp PG ≤ 10 ms |
| COST-05 | D + C | Từng lượt, tốc độ truy vấn 256 hàng mỗi giây có R ≥ 0,95. Đỉnh RSS và giây CPU gateway trên 1.000 hàng có R ≤ 1,10. Không tăng giới hạn kênh, gói, hàng, bộ nhớ kết quả hay số kết nối |
| OPS-05 | D + A/C | Không sai dữ liệu, lỗi ngoài dự kiến hay phiên thừa. Tải ổn định không vượt số phiên đã yêu cầu, về 0 trong 5 giây sau mỗi đường. Giữ TDS-04, PG-TLS-04, MAP-04, CAP-04 và OPS-04. Xác minh image ứng viên đọc qua TLS hai chặng |
| BACK-05 | D + A/B/C | Khôi phục G4 từ đúng SHA và cấu hình đã lưu, mở lại client thử, đọc đúng dữ liệu và ghi thời gian. Số phiên và lệnh thử trở về 0. Không phát lại lệnh đang trả dở |

**Phạm vi thời gian hủy.** Mốc 3 giây chỉ áp dụng khi đường hủy có TLS hợp lệ. Khi sai tên, sai CA hoặc PG tắt TLS, yêu cầu gửi hủy phải thất bại an toàn. Giữ kiểm tra riêng về đếm lỗi và dọn phiên tối đa 7 giây trong bộ thử G4 vì PG có `statement_timeout` 5 giây. Không đưa lỗi được tạo chủ đích vào thống kê tải.

## Hồ sơ cần bàn giao

1. **Đúng chức năng.** D chạy lại [toàn bộ lệnh hồi quy](../../README.md) trên checkout sạch và [kiểm tra image](../../deploy/README.md). Ghi số test cũ, mới, bị bỏ qua và lý do. G4 có 50 unit test, một ca Rust tích hợp cần `tests/g4.py`, 16 ca qua SqlClient và LOAD-01. Cần thấy cả hai dòng PASS CAN-04 trong log tích hợp. Lưu kết quả theo từng mã, kèm SHA và tệp bằng chứng.
2. **Đúng phạm vi.** Lưu bảng dữ liệu chuẩn của B, thống kê gói và mốc thời gian của A, kết quả kiểm tra quyền và lệnh bị chặn của C, báo cáo ba đường của D. Phân biệt dữ liệu lịch sử, phép đo nhanh, phép đo riêng một công đoạn và kết quả dài. Không tạo kết quả G5 từ số liệu G4.
3. **Đúng ứng viên.** Bản được đo dài cũng là bản đã chạy hồi quy. Khi đổi mã thực thi, cấu hình, bộ thử hay phụ thuộc có ảnh hưởng tới phép đo, ghi nhận thay đổi và chạy lại phần bị ảnh hưởng. Cần chạy lại hồ sơ dài để duyệt một binary khác.
4. **Kiểm tra cách tính.** D viết test cho ranh giới 20%, vượt 5% ở một lượt, thiếu một đường, ít mẫu, p99 tăng, chia cho 0, trùng số lượt và dừng giữa lần đo. Chỉ ghi đạt khi tất cả điều kiện cùng đạt. Báo rõ lý do khi chưa đủ dữ liệu.

## Quyết định và phục hồi trong lab

- **Có thể giữ ứng viên** khi đủ bằng chứng cho cả 10 mã, A/B/C xác nhận phần mình và D cập nhật [bảng điều phối](../status.md). Kết quả này chỉ cho phép dùng ứng viên làm mốc lab tiếp theo.
- **Chưa kết luận** khi sai điều kiện máy, thiếu mẫu hoặc công cụ đo bị gián đoạn. Giữ log và lý do. Nếu cần kéo dài, đo lại đủ ba lượt và ba đường ở mức bị ảnh hưởng theo cùng thời lượng đã chốt. Không chọn riêng lượt thuận lợi. Khi có lỗi thực thi, ghi không đạt và sửa trước khi thử lại.
- **Dừng và giữ G4** nếu sai dữ liệu, có truy cập ngoài quyền, mất TLS, không hủy được an toàn, vượt ngân sách hay không đạt mục tiêu. Ghi lại biến thể, số đo và nguyên nhân. Thay đổi không tạo lợi ích rõ ràng được loại khỏi ứng viên.

**Diễn tập BACK-05.** Giữ G4 và G5 ở hai cổng loopback trên cùng fixture riêng. Xác nhận đúng SHA, chứng chỉ và role của từng bản. Cho client thử đọc qua G5 rồi mô phỏng quyết định quay lui. D ngừng cấp phiên G5, A gửi SIGTERM và kiểm tra `/ready` cùng thời hạn rút phiên, C đếm lệnh và kết nối của từng bản. D mở kết nối mới về G4 và B đối chiếu dữ liệu 256 hàng. Đo từ tín hiệu dừng tới khi đọc đúng toàn bộ và ghi riêng thời điểm dọn sạch. Chưa đặt hạn phục hồi cho ứng dụng thật. Không thay tuyến staging hay production.

Quay lại [kế hoạch G5](../g5.md) hoặc [hướng dẫn phối hợp](../coordination.md).
