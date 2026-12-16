import { ApiProperty } from '@nestjs/swagger';
import { IsNumber, IsPositive, Matches } from 'class-validator';

const CODE = /^[A-Za-z]{3,5}$/;

export class CurrencyPairQueryDto {
  @ApiProperty({ example: 'EUR', description: 'Currency the buyer pays in' })
  @Matches(CODE)
  from!: string;

  @ApiProperty({ example: 'USD', description: 'Currency the organizer settles in' })
  @Matches(CODE)
  to!: string;
}

export class ConvertCheckoutDto extends CurrencyPairQueryDto {
  @ApiProperty({ example: 100 })
  @IsNumber({ allowNaN: false, allowInfinity: false })
  @IsPositive()
  amount!: number;
}
