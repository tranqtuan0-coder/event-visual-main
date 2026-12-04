-- PDF gốc của phiếu (để xem lại trên trang chi tiết). NULL với tiệc đã lưu trước khi có cột này.
ALTER TABLE events ADD COLUMN pdf BYTEA;
