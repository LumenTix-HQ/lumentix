import { MigrationInterface, QueryRunner } from 'typeorm';

export class SoftDeleteEvents1770800000000 implements MigrationInterface {
  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "events" ADD COLUMN IF NOT EXISTS "deletedAt" TIMESTAMP',
    );
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "events" DROP COLUMN IF EXISTS "deletedAt"',
    );
  }
}
