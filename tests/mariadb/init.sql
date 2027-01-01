CREATE DATABASE rowbeacon_reference CHARACTER SET utf8mb4;
CREATE TABLE rowbeacon_reference.regions (id INT PRIMARY KEY);
INSERT INTO rowbeacon_reference.regions VALUES (1);

USE rowbeacon_test;

CREATE TABLE `order café` (
    id INT PRIMARY KEY,
    region_id INT REFERENCES rowbeacon_reference.regions(id),
    exact_value DECIMAL(65,38) NOT NULL,
    big_id BIGINT UNSIGNED NOT NULL,
    document JSON,
    payload BLOB,
    computed INT AS (id + 1) STORED
) ENGINE=InnoDB;
INSERT INTO `order café` (id, region_id, exact_value, big_id, document, payload)
VALUES (1, 1, 9007199254740993000000.12345678901234567890123456789012345678,
        18446744073709551615, '{"large": 9007199254740993}', X'00FF02'),
       (2, 1, 1, 0, 'null', NULL),
       (3, NULL, 0, 0, NULL, NULL);

CREATE TABLE changes (id INT PRIMARY KEY) ENGINE=InnoDB;
CREATE VIEW order_ids AS SELECT id FROM `order café`;
CREATE PROCEDURE fixture_routine() SELECT 1;

CREATE USER 'rowbeacon_reader'@'%' IDENTIFIED BY 'rowbeacon_reader';
GRANT SELECT ON rowbeacon_test.* TO 'rowbeacon_reader'@'%';
GRANT SELECT ON rowbeacon_reference.* TO 'rowbeacon_reader'@'%';
GRANT SELECT ON rowbeacon_reference.* TO 'rowbeacon_test'@'%';

CREATE ROLE fixture_reader;
GRANT SELECT ON rowbeacon_test.* TO fixture_reader;
CREATE USER 'rowbeacon_role_reader'@'%' IDENTIFIED BY 'rowbeacon_role_reader';
GRANT fixture_reader TO 'rowbeacon_role_reader'@'%';
SET DEFAULT ROLE fixture_reader FOR 'rowbeacon_role_reader'@'%';
