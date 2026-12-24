# Quyết định G7 ngày 24-12-2026

**Giữ G6 `22b6e86` trong lab.** Ứng viên G7 `519a6cc` đạt 10/12 mã. Hai mã còn mở là REG-07 và LOAD-07. Không đưa G7 vào staging, không chuyển lưu lượng. Giữ sẵn client Customers và dừng dùng S/J/K khi quay lui.

| Nhóm | Lượt | Kết quả đối chiếu | Giới hạn |
|---|---|---:|---:|
| [REG-06](legacy/reg/result.json) | 1 phiên, 256 hàng, lượt 3 | p99 bằng 125,01% G5 | ≤ 110% |
| [LOAD-06](legacy/pages/result.json) | 10 phiên, cỡ 1.000, lượt 1 | p95 bằng 114,64% G5 | ≤ 110% |
| [LOAD-07](sales/result.json) | 10 phiên, cỡ 1.000, lượt 1 | Δ p95 bằng 50,236 ms | ≤ 50 ms |

D đã chạy đủ 93 đường và giữ thêm 30 đường hiệu chuẩn không đạt. [Manifest](manifest.json) ghi SHA, mã băm, thời gian và từng quyết định. [Kết quả chi tiết](../../../../g7/results.md) ghi việc còn mở cho bốn luồng. [Phiếu staging](../../../../g4/inputs.md) tiếp tục chờ Q-01, Q-03 và Q-04.

[BACK-07](lab.json) xác nhận G6 đọc lại 256 khách sau 408,961 ms, hoàn tất rút phiên sau 425,190 ms. Lượt riêng đọc 2.501 khách bằng 11 RPC. Không còn phiên hoặc khóa thử. Giữ nguyên ngưỡng. Bản sửa phải đo lại đủ bộ.
