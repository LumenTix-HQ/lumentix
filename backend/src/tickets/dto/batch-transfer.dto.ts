import { ApiProperty } from '@nestjs/swagger';
import { Type } from 'class-transformer';
import {
  ArrayMaxSize,
  ArrayNotEmpty,
  IsArray,
  IsUUID,
  ValidateNested,
} from 'class-validator';

export class BatchTransferItemDto {
  @ApiProperty()
  @IsUUID()
  ticketId!: string;

  @ApiProperty()
  @IsUUID()
  recipientUserId!: string;
}

export class BatchTransferDto {
  @ApiProperty({ type: [BatchTransferItemDto] })
  @IsArray()
  @ArrayNotEmpty()
  @ArrayMaxSize(50)
  @ValidateNested({ each: true })
  @Type(() => BatchTransferItemDto)
  transfers!: BatchTransferItemDto[];
}
