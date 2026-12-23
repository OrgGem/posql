# Quyết định G6 · 23-12-2026 UTC

**Giữ ứng viên trong lab.** Cả 10 tiêu chí trên [bảng nghiệm thu](../../../../g6/results.md) đạt. Bản G6 là `22b6e86a3d5fd38b75696ad086e4bab64a502e25`, mốc đối chứng và quay lui là `316658d64fc55ce024c7e118ed583d2226f46cd1`. Áp dụng [tiêu chí đã push trước khi triển khai](https://github.com/OrgGem/posql/commit/14f35f40ef40eead74587e075cf4c401c0c87ccc).

- [Hồi quy](checks.log), [image](images.log) và [chức năng, dữ liệu, quay lui](lab.json) đạt. Hồ sơ chức năng dùng client Debug. Bài tải dùng cùng client Release cho hai gateway.
- [Đối chứng G5/G5](aa01/result.json) đạt ba cặp trong ±5%. [REG-06](reg/result.json) đạt chín cặp. [LOAD-06](pages/result.json) đạt 12 cặp. Đã kiểm tra lại cả 51 đường bằng bộ chấm và đối chiếu mã băm gateway với bài chức năng. Hai bài tải dùng cùng mã băm client và đối chứng PG. Mỗi thư mục có manifest, tiến độ cuối, số liệu từng đường và kết quả.
- [LOAD-01 mặc định](load-legacy.json), [LOAD-01 cấu hình CI](load-ci.json), [kiểm tra nhanh](quick/result.json), [chẩn đoán riêng](probe/result.json) đều đã chạy. [Phép thử G5 cũ](legacy-lab.json) và [kiểm tra cỡ dữ liệu cũ](legacy-probe/manifest.json) dùng G4 làm đối chứng hồi quy. Chỉ dùng bộ đo G6 để kết luận về so sánh G6 và G5.
- Giữ một phiên TDS trên một kết nối PG, giới hạn 1.000 hàng và 1 MiB ước tính mỗi kết quả. Khi quay lui, dừng mẫu RPC có TOP tham số, chuyển sang mẫu hằng và mở phiên mới. Không phát lại truy vấn đã trả dở.
- Staging giữ nguyên 0/11. Q-01, Q-03 và Q-04 vẫn mở. Không dùng các kết quả này để cam kết SLA.
