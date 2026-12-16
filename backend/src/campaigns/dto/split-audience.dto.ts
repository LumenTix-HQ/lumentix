import { ArrayMaxSize, IsArray, IsObject, IsOptional, IsUUID } from 'class-validator';
import { ApiProperty, ApiPropertyOptional } from '@nestjs/swagger';

export class SplitAudienceDto {
  @ApiProperty({ description: 'User ids to split across the campaign variants and send to', type: [String] })
  @IsArray()
  @ArrayMaxSize(1000)
  @IsUUID('4', { each: true })
  recipientUserIds!: string[];

  @ApiPropertyOptional({
    description:
      'Relative weight per variant id, e.g. { "<variantId>": 70, "<variantId>": 30 }. Defaults to an even split across all variants.',
  })
  @IsOptional()
  @IsObject()
  variantWeights?: Record<string, number>;
}
