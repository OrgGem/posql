# G7 · Kết quả hiệu năng trên f31d5a7

**Đạt 12/12 tiêu chí lab. G7 là mốc lab mới. Giữ G6 `22b6e86` để quay lui.** Chỉ áp dụng trong lab. [Staging](../g4/acceptance.md) tiếp tục mở 0/11.

Trên 9 bộ ba truy vấn 256 hàng, p95 giảm 12,55–17,04% và thông lượng tăng 10,99–14,74% so với G5. Tất cả 12 cặp phân trang Customers và 3 cặp cùng RPC đều đạt. Với 75.470 lượt đọc đơn hàng qua G7, chênh lệch p95 lớn nhất là 62,378 ms ở trang 256 và 33,955 ms ở trang 1.000, dưới giới hạn 120 và 50 ms tương ứng.

[Kiểm chứng review trên một triệu đơn](review.md) là thử nghiệm riêng. Kết quả bên dưới thuộc mã gốc đã chấm trên `f31d5a7`.

## Các lượt từng vượt giới hạn

Đối chiếu với [lần G7 ban đầu](results-519a6cc.md). [Bản tối ưu đầu](results-a839330.md) còn một cặp phân trang không đạt. Mỗi số dưới đây dùng đối chứng chạy trong cùng bộ, G5 cho Customers và PostgreSQL trực tiếp cho đơn hàng. Ngưỡng p99 của truy vấn 256 hàng và p95 phân trang là 110% đối chứng. Phân trang yêu cầu tốc độ tối thiểu 90%. Đơn hàng cỡ 1.000 có ngân sách 50 ms.

| Tải | Cỡ | Phiên | Lượt | Mốc | G5 hoặc PG (ms) | G7 (ms) | G7 so với gốc |
|---|---:|---:|---:|---:|---:|---:|---:|
| Customers | 256 | 1 | 3 | p99 | 2,879 | 2,531 | 87,91% |
| Phân trang | 256 | 1 | 1 | p95 | 23,869 | 23,204 | 97,21% · tốc độ 108,93% |
| Phân trang | 1000 | 10 | 1 | p95 | 37,283 | 33,218 | 89,10% |
| Đơn hàng | 1000 | 10 | 1 | p95 | 25,290 | 59,245 | Δ 33,955 ms |

Mọi lượt đều đạt các điều kiện đã khóa trước khi phát triển.

[Quyết định](../evidence/g7/f31d5a7/lab-20261224/decision.md) · [Manifest](../evidence/g7/f31d5a7/lab-20261224/manifest.json) · [Chức năng và quay lui](../evidence/g7/f31d5a7/lab-20261224/lab.json) · [Nhật ký](../evidence/g7/f31d5a7/lab-20261224/checks.log) · [Image](../evidence/g7/f31d5a7/lab-20261224/images.log) · [Tái hiện](benchmark.md) · [Bàn giao](../status.md)

## Phạm vi và tính toàn vẹn

- Chốt [ngưỡng](acceptance.md) tại `7e0c527`. Đo trên checkout sạch `f31d5a7104647da5bb353f3414889f4907f4f028`, gateway SHA-256 `53b976875363268e63b594b5718df434fe96304680c632ca4a0fe76d948d2dca`. Giữ G5 `316658d` cho hồi quy cũ và G6 `22b6e86` cùng RPC và quay lui. Vị trí `g6` trong `legacy/reg` và `legacy/pages` ghi số liệu ứng viên G7 mặc định. `sales-v2` dùng cùng binary, phải bật riêng.
- Debian 13, cgroup 4 CPU và 32 GiB RAM, Rust 1.95.0, .NET SDK 10.0.405, SqlClient 6.1.8, PostgreSQL 17.12 tạm. TLS TDS, PG loopback NoTls trong bộ lịch sử. Cả hai chặng đều xác minh CA cho cùng RPC G6/G7 và đọc đơn. Không tải SQL Server, không dùng mã đối chiếu MSSQL Rust cục bộ. Chưa có nghiệm thu trên ứng dụng thật.
- Ngày 24-12-2026 UTC, từ 14:22:15 tới 18:28:51. Đã chạy đủ 93 đường. Cả hai nhóm hiệu chuẩn đều đạt ngay lần đầu. Chấm từng cặp trước khi làm tròn. Không gộp phân vị hoặc loại lượt chậm.

## Ma trận nghiệm thu

| Mã | Kết quả | Bằng chứng |
|---|---|---|
| COMPAT-07 | Đạt | 17/17 ca G1–G3, 8 từ chối cũ và 22 từ chối G6. Thiếu biến hoặc chọn `customers-v1` đều đọc được khi chưa có Orders và từ chối 11 mẫu mới. Ba giá trị cấu hình sai bị chặn |
| SES-07 | Đạt | Hai phiên đồng thời và kết nối mới. 8 lệnh phiên, 5 lần gọi executor, 9 hàng dữ liệu, 1 lệnh bị từ chối. Kiểm byte NOCOUNT, DONE và phản hồi không tên |
| JOIN-07 | Đạt | So từng cột với [mẫu F/L](workload.md) và PG độc lập. Hai lượt L cần 11 và 4 trang, mỗi lượt có thêm K1. Tổng 17 lệnh, 5.004 hàng. Có thử 0, 256, 1.001, khóa âm, thưa và biên int |
| TYPE-07 | Đạt | BITN true/false/NULL, tên và kiểu khi rỗng, ISNULL và COUNT. 50 đơn vị UTF-16 thành công, vượt giới hạn trả 50002. Tràn int4 kiểm riêng ở PG, mô phỏng lỗi ở gateway. Không tạo hàng tỷ bản ghi |
| REJ-07 | Đạt | Sau S3, 24 lỗi 50001, 2 đối chứng, 4 hàng, 0 lỗi thực thi và 0 lệnh phiên mới. Phiên vẫn đọc được |
| MAP-07 | Đạt | 12 thay đổi về quyền và schema. Thử J2 rỗng, TOP 0, K1 và probe. Kiểm kiểu kết quả, nguồn, bảng kế thừa và mất quyền trong phiên nóng |
| LIVE-07 | Đạt | Đổi tên khách, thêm và xóa đơn giữa hai trang. Thay riêng từng bảng làm đổi OID, chuẩn bị lại khi cần, không dùng chung cache giữa phiên. Bảy cây EXPLAIN |
| CAN-07 | Đạt | Tám ca hủy hoặc ngắt khi đợi khóa và khi đang ghi TLS, NOCOUNT OFF/ON. Dọn trong 105,203–181,950 ms. CA sai dọn sau 5.047,169 ms |
| OPS-07 | Đạt | Hai image không đặc quyền trên cả hai hồ sơ, TLS, giới hạn phiên, log, số liệu và dừng. Thiếu Orders chỉ làm `/ready` của sales-v2 trả 503. Dọn xong mọi phiên thử |
| REG-07 | Đạt | Đạt [9/9](../evidence/g7/f31d5a7/lab-20261224/legacy/reg/result.json) bộ ba, [12/12](../evidence/g7/f31d5a7/lab-20261224/legacy/pages/result.json) cặp phân trang và [3/3](../evidence/g7/f31d5a7/lab-20261224/compat/result.json) cặp cùng RPC |
| LOAD-07 | Đạt | Đạt [12/12](../evidence/g7/f31d5a7/lab-20261224/sales/result.json) cặp. Δ p95 nhiều nhất 62,378 / 120 ms và 33,955 / 50 ms |
| BACK-07 | Đạt | Sau SIGTERM từ chối kết nối mới sau 0,950 ms, G6 đọc 256 khách sau 410,916 ms, rút xong sau 426,986 ms. Đọc lại 2.501 khách trong 11 RPC, từ chối 11 mẫu mới. Còn 0 phiên và khóa |

## Hồi quy và hiệu chuẩn

Đạt 90 test Rust thường, 6 ca Rust chạy riêng, 33 test Python, fmt, Clippy, doc test, actionlint bốn workflow, build .NET Debug và Release, PostgreSQL tham chiếu, SqlClient G1–G4, [G5](../evidence/g7/f31d5a7/lab-20261224/legacy/g5-lab.json), [G6](../evidence/g7/f31d5a7/lab-20261224/legacy/lab.json) và G7. Hai chế độ tải dài lịch sử `load.py --full` của G3 và `g5_load.py full` so với G4 nằm ngoài lịch này. Hai image đều đạt trên cả hai hồ sơ. D thu hồi cache build riêng của PoSQL trước khi dựng image.

LOAD-01 chạy chín cặp mỗi cấu hình. Δ p95 truy vấn nhỏ cao nhất [3,011 ms](../evidence/g7/f31d5a7/lab-20261224/legacy/load-default.json) ở mặc định và [1,838 ms](../evidence/g7/f31d5a7/lab-20261224/legacy/load-ci.json) theo cấu hình CI. Trong hồi quy dài G7, Δ p95 cao nhất 1,796 ms.

Hai vị trí A/A chạy cùng binary. Giữ lần đầu có 3/3 cặp trong ±10% và ít nhất 2/3 trong ±5%. Bảng ghi độ lệch p95 của B so với A.

| Bản · lần | Lượt 1 | Lượt 2 | Lượt 3 | Trong ±5% | Kết quả |
|---|---:|---:|---:|---:|---:|
| [G5 · 01](../evidence/g7/f31d5a7/lab-20261224/legacy/calibration/result.json) | -4,19% | -5,49% | 1,75% | 2 | Đạt |
| [G6 · 01](../evidence/g7/f31d5a7/lab-20261224/calibration/result.json) | 2,16% | 1,27% | -0,46% | 3 | Đạt |

## REG-07 · Hồi quy và phân trang Customers

Truy vấn 256 hàng có p95 tối đa 87,45% G5, p99 tối đa 100,04%, thời gian tới hàng đầu ở p95 tối đa 85,84%. Tốc độ tối thiểu 110,99%, RSS tối đa 98,93%, CPU trên mỗi 1.000 hàng tối đa 86,03%. Độ trễ và Δ nhỏ tính bằng ms.

| Phiên | Lượt | p95 G5 | p95 G7 | p99 G5 | p99 G7 | Tỷ lệ p99 | Tỷ lệ thông lượng | Δ nhỏ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 2,112 | 1,822 | 2,884 | 2,839 | 98,44% | 111,95% | 0,356 |
| 1 | 2 | 2,082 | 1,802 | 2,619 | 2,620 | 100,04% | 111,92% | 0,314 |
| 1 | 3 | 2,103 | 1,816 | 2,879 | 2,531 | 87,91% | 112,31% | 0,356 |
| 5 | 1 | 4,355 | 3,700 | 6,025 | 4,693 | 77,89% | 113,20% | 0,998 |
| 5 | 2 | 4,383 | 3,822 | 5,609 | 5,086 | 90,68% | 111,45% | 1,038 |
| 5 | 3 | 4,284 | 3,675 | 5,224 | 4,644 | 88,90% | 112,17% | 0,974 |
| 10 | 1 | 6,662 | 5,664 | 9,426 | 7,792 | 82,66% | 112,77% | 1,796 |
| 10 | 2 | 6,429 | 5,622 | 8,215 | 7,417 | 90,29% | 110,99% | 1,733 |
| 10 | 3 | 6,638 | 5,507 | 8,918 | 7,265 | 81,46% | 114,74% | 1,748 |

### Phân trang 2.501 khách

| Cỡ | Phiên | Lượt | p95 G5 | p95 G7 | p99 G7 | p95 G7 / gốc | Lượt/s G7 | Tỷ lệ thông lượng |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 23,869 | 23,204 | 28,157 | 97,21% | 53,94 | 108,93% |
| 256 | 1 | 2 | 25,195 | 21,316 | 24,820 | 84,60% | 54,73 | 114,83% |
| 256 | 1 | 3 | 24,620 | 20,990 | 26,284 | 85,26% | 55,66 | 116,63% |
| 256 | 10 | 1 | 70,466 | 62,026 | 66,802 | 88,02% | 186,36 | 114,05% |
| 256 | 10 | 2 | 70,700 | 61,347 | 65,068 | 86,77% | 187,93 | 115,56% |
| 256 | 10 | 3 | 69,786 | 62,742 | 69,655 | 89,91% | 185,96 | 113,41% |
| 1000 | 1 | 1 | 12,072 | 10,698 | 14,667 | 88,62% | 113,42 | 116,90% |
| 1000 | 1 | 2 | 12,645 | 10,618 | 14,840 | 83,97% | 112,49 | 119,18% |
| 1000 | 1 | 3 | 12,120 | 10,516 | 12,136 | 86,77% | 113,99 | 117,27% |
| 1000 | 10 | 1 | 37,283 | 33,218 | 37,507 | 89,10% | 377,24 | 114,25% |
| 1000 | 10 | 2 | 37,829 | 33,421 | 41,673 | 88,35% | 377,35 | 115,05% |
| 1000 | 10 | 3 | 42,408 | 32,549 | 36,823 | 76,75% | 383,97 | 119,94% |

### Cùng RPC trên G6 và G7

| Cỡ | Phiên | Lượt | p95 G6 | p95 G7 | p99 G7 | p95 G7 / gốc | Lượt/s G7 | Tỷ lệ thông lượng |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 10 | 1 | 75,632 | 67,116 | 74,146 | 88,74% | 172,49 | 113,97% |
| 256 | 10 | 2 | 75,997 | 66,378 | 71,282 | 87,34% | 174,31 | 115,13% |
| 256 | 10 | 3 | 75,780 | 70,834 | 90,195 | 93,47% | 168,69 | 111,49% |

## LOAD-07 · Đếm và đọc 2.501 đơn

Qua G7, 75.470 lượt hoàn chỉnh, 553.120 yêu cầu, 188.825.940 hàng đã kiểm gồm cả K1. Không lỗi, từ chối hay khóa còn lại. So với PG trực tiếp, tỷ lệ thông lượng thấp nhất 36,54% so với sàn 20%. Mỗi lượt 12 hoặc 5 yêu cầu, ngân sách Δ p95 tương ứng 120 hoặc 50 ms.

| Cỡ | Phiên | Lượt | p95 PG | p95 G7 | p99 G7 | Δ p95 (ms) | Lượt/s G7 | Tỷ lệ thông lượng |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 13,921 | 32,823 | 39,870 | 18,902 | 34,64 | 40,26% |
| 256 | 1 | 2 | 13,107 | 32,977 | 37,062 | 19,870 | 34,96 | 39,88% |
| 256 | 1 | 3 | 13,618 | 32,981 | 35,846 | 19,363 | 34,75 | 40,74% |
| 256 | 10 | 1 | 52,213 | 109,153 | 117,503 | 56,940 | 106,25 | 42,23% |
| 256 | 10 | 2 | 50,150 | 112,528 | 120,604 | 62,378 | 103,47 | 40,35% |
| 256 | 10 | 3 | 53,959 | 111,921 | 119,328 | 57,962 | 104,13 | 42,50% |
| 1000 | 1 | 1 | 6,920 | 17,083 | 22,450 | 10,163 | 68,37 | 38,01% |
| 1000 | 1 | 2 | 6,766 | 17,150 | 21,849 | 10,384 | 68,23 | 36,54% |
| 1000 | 1 | 3 | 6,929 | 17,007 | 21,924 | 10,078 | 68,93 | 38,36% |
| 1000 | 10 | 1 | 25,290 | 59,245 | 67,883 | 33,955 | 208,34 | 38,63% |
| 1000 | 10 | 2 | 25,845 | 57,551 | 64,660 | 31,706 | 212,14 | 39,05% |
| 1000 | 10 | 3 | 25,575 | 57,493 | 64,309 | 31,918 | 212,97 | 39,71% |

### Chi phí từng bước qua gateway

Độ trễ p95 theo ms. CPU ghi theo ms trên 1.000 hàng. Các tệp [đơn hàng](../evidence/g7/f31d5a7/lab-20261224/sales/trials.jsonl), [phân trang](../evidence/g7/f31d5a7/lab-20261224/legacy/pages/trials.jsonl), [cùng RPC](../evidence/g7/f31d5a7/lab-20261224/compat/trials.jsonl) và [256 khách](../evidence/g7/f31d5a7/lab-20261224/legacy/reg/trials.jsonl) lưu cả p50, p95, p99, số mẫu và RSS. Xem p99 như số chẩn đoán nếu dưới 1.000 mẫu.

| Cỡ | Phiên | Lượt | Lượt G7 | K1 p95 | J1 p95 | J2 đầu p95 | Rỗng p95 | CPU ms/1k | RSS MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 2.079 | 2,650 | 3,649 | 3,612 | 1,848 | 3,456 | 13,62 |
| 256 | 1 | 2 | 2.098 | 2,640 | 3,614 | 3,710 | 1,861 | 3,430 | 13,75 |
| 256 | 1 | 3 | 2.085 | 2,736 | 3,695 | 3,751 | 1,878 | 3,429 | 13,60 |
| 256 | 10 | 1 | 6.381 | 11,840 | 13,410 | 13,501 | 9,108 | 2,615 | 15,30 |
| 256 | 10 | 2 | 6.213 | 12,167 | 13,706 | 13,757 | 9,499 | 2,639 | 15,14 |
| 256 | 10 | 3 | 6.254 | 12,173 | 13,784 | 13,864 | 9,317 | 2,646 | 15,02 |
| 1000 | 1 | 1 | 4.103 | 2,789 | 5,107 | 4,852 | 2,007 | 2,264 | 13,64 |
| 1000 | 1 | 2 | 4.095 | 2,810 | 5,058 | 4,782 | 2,002 | 2,292 | 13,59 |
| 1000 | 1 | 3 | 4.136 | 2,773 | 5,083 | 4,796 | 1,936 | 2,260 | 13,58 |
| 1000 | 10 | 1 | 12.506 | 13,552 | 17,121 | 16,481 | 10,718 | 1,663 | 15,03 |
| 1000 | 10 | 2 | 12.735 | 13,105 | 16,596 | 15,904 | 10,435 | 1,607 | 15,12 |
| 1000 | 10 | 3 | 12.785 | 13,027 | 16,753 | 15,816 | 10,410 | 1,650 | 15,48 |

[Thử riêng một phiên](../evidence/g7/f31d5a7/lab-20261224/probe/trials.jsonl) ghi số lần chuẩn bị SELECT khi đổi K1 → J1 → J2. Cỡ 256 có 62 lượt, chuẩn bị 186 lần và dùng lại 558 lần. Cỡ 1.000 có 125 lượt, chuẩn bị 375 lần và dùng lại 250 lần. Dùng lại J2 cho đến trang rỗng. Không lưu kết quả hoặc quyết định quyền. Bảy cây EXPLAIN nằm trong [hồ sơ PG](../evidence/g7/f31d5a7/lab-20261224/lab.json).

## Chẩn đoán ngoài lịch chấm

[Tệp chẩn đoán](../evidence/g7/f31d5a7/lab-20261224/diagnose.json) ghi các lượt 8 giây làm nóng và 15 giây đo với profile bật. Hai cột đầu sau SHA là độ trễ phía client. Bốn công đoạn ghi p95 theo µs. Biên dịch tính trên mọi yêu cầu, ba cột sau chỉ tính các trang đủ cỡ. CPU của toàn cgroup gồm cả tiến trình khác. Không cộng các phân vị hoặc dùng chẩn đoán để thay số chấm.

| Tải | SHA | p95 ms | p99 ms | Biên dịch | PG | Mã hóa | Ghi | Kỳ CPU bị hạn chế |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| reg 1 × 256 | 519a6cc | 2,277 | 2,886 | 66 | 1982 | 21 | 115 | 0/150 |
| reg 1 × 256 | f31d5a7 | 2,010 | 3,404 | 62 | 1690 | 19 | 113 | 0/150 |
| pages 10 × 1000 | f31d5a7 | 36,572 | 41,309 | 178 | 11174 | 155 | 584 | 96/150 |
| pages 10 × 1000 | 519a6cc | 40,391 | 43,973 | 194 | 12342 | 194 | 569 | 83/150 |
| sales 10 × 1000 | 519a6cc | 69,255 | 83,856 | 431 | 17310 | 227 | 722 | 21/151 |
| sales 10 × 1000 | f31d5a7 | 61,687 | 69,163 | 370 | 15601 | 167 | 722 | 5/150 |
| pages 1 × 256 | f31d5a7 | 23,266 | 26,261 | 75 | 2192 | 19 | 133 | 0/150 |
| pages 1 × 256 | 519a6cc | 25,421 | 26,924 | 74 | 2395 | 22 | 124 | 0/150 |

[Bộ đếm CPU theo đường](../evidence/g7/f31d5a7/lab-20261224/cgroup.json) lấy chênh lệch `cpu.stat` của cgroup trong từng khoảng 5 giây có cả hai đầu cùng pha đo. Đánh số từ 1 theo lịch của từng nhóm. Bỏ phần biên ngắn hơn một khoảng. Đây là số liệu bổ sung. Các ngưỡng CPU vẫn dùng thời gian của chính tiến trình theo bộ chấm.

## Bàn giao

- [A](../streams/a-tds.md) giữ cửa sổ tám hàng, đo riêng hàng đầu và kiểm hủy khi TLS bị chặn.
- [B](../streams/b-compiler.md) giữ thứ tự bind, cách tính giới hạn UTF-16 và các ca từ chối. Không thêm cache theo giá trị.
- [C](../streams/c-postgres.md) kiểm quyền và OID từng trang, chờ rollback trước khi phục vụ tiếp. `lock_us` gồm BEGIN và LOCK, `catalog_us` chỉ là thời gian còn chờ sau batch.
- [D](../streams/d-integration.md) giữ nguyên đối chứng, lịch đo và các lần chưa đạt. Chờ Q-01, Q-03, Q-04 trong [phiếu staging](../g4/inputs.md).
